use std::collections::HashMap;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::{Duration, Instant};

use calloop::channel::Channel;
use calloop::generic::Generic;
use calloop::timer::{TimeoutAction, Timer};
use calloop::{EventLoop, Interest, Mode, PostAction};
use cpui::{App, Context, Key, Offscreen};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::delegate_compositor;
use smithay_client_toolkit::delegate_keyboard;
use smithay_client_toolkit::delegate_layer;
use smithay_client_toolkit::delegate_output;
use smithay_client_toolkit::delegate_pointer;
use smithay_client_toolkit::delegate_registry;
use smithay_client_toolkit::delegate_seat;
use smithay_client_toolkit::delegate_shm;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::reexports::protocols::wp::viewporter::client::{
    wp_viewport::WpViewport, wp_viewporter::WpViewporter,
};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers};
use smithay_client_toolkit::seat::pointer::{
    BTN_LEFT, BTN_MIDDLE, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler,
};
use smithay_client_toolkit::seat::{Capability, SeatHandler, SeatState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use waybar_ipc::{IpcRequest, socket_path};
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{Connection, QueueHandle, delegate_noop};

use crate::layer_shell::{PopupAlign, PopupGeometry};
use crate::theme::OmarchyTheme;

/// Application trait for the persistent multi-plugin daemon.
pub trait DaemonApp: App {
    type Event: Send + 'static;

    /// Handle an IPC command (`omarchy-waybar cmd <action> [arg]`).
    fn handle_command(&mut self, action: &str, arg: &str) -> Vec<(String, String)>;

    /// Handle an async event pushed from a background backend worker.
    fn handle_event(&mut self, event: Self::Event) -> Vec<(String, String)>;

    fn popup_needs_redraw(&self, event: Option<&Self::Event>) -> bool;

    /// Called once per second for clock ticks and active countdown updates.
    fn on_tick(&mut self) -> Vec<(String, String)>;

    /// Current cached Waybar JSON line for `module`.
    fn current_bar_line(&self, module: &str) -> Option<String>;

    /// Active popup panel id & geometry, or `None` when closed.
    fn active_panel(&self) -> Option<(String, PopupGeometry)>;

    /// Dismiss the currently open panel (e.g. clicking backdrop or pressing Esc).
    fn close_panel(&mut self) -> Vec<(String, String)>;
}

struct ActivePopup {
    panel_id: String,
    geom: PopupGeometry,
    backdrop: LayerSurface,
    backdrop_viewport: Option<WpViewport>,
    backdrop_pool: Option<SlotPool>,
    card: LayerSurface,
    card_pool: Option<SlotPool>,
    card_configured: bool,
    frame_pending: bool,
    surface_width: u32,
    surface_height: u32,
    scale: f32,
    offscreen: Option<Offscreen>,
    opened_at: Instant,
    focus_settled: bool,
}

impl Drop for ActivePopup {
    fn drop(&mut self) {
        if let Some(vp) = self.backdrop_viewport.take() {
            vp.destroy();
        }
    }
}

struct ClientConn {
    stream: UnixStream,
    read_buf: Vec<u8>,
    watched_module: Option<String>,
}

pub struct DaemonHost<A: DaemonApp> {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    compositor_state: CompositorState,
    layer_shell: LayerShell,
    viewporter: Option<WpViewporter>,
    shm: Shm,
    qh: QueueHandle<Self>,

    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,

    theme: OmarchyTheme,
    ctx: Context,
    popup: Option<ActivePopup>,
    needs_redraw: bool,

    listener: UnixListener,
    next_client_id: u64,
    clients: HashMap<u64, ClientConn>,

    app: A,
}

impl<A: DaemonApp> DaemonHost<A> {
    fn broadcast(&mut self, updates: Vec<(String, String)>) {
        if updates.is_empty() {
            return;
        }
        let mut dead = Vec::new();
        for (module, line) in updates {
            if line.is_empty() {
                continue;
            }
            for (&cid, client) in self.clients.iter_mut() {
                if client.watched_module.as_deref() == Some(module.as_str()) {
                    if client.stream.write_all(line.as_bytes()).is_err() {
                        dead.push(cid);
                    }
                }
            }
        }
        for cid in dead {
            self.clients.remove(&cid);
        }
    }

    fn place_card(
        theme: &OmarchyTheme,
        compositor: &CompositorState,
        card: &LayerSurface,
        geom: PopupGeometry,
    ) -> (u32, u32) {
        let shadow_ext = theme.popup_shadow_extent() as u32;
        let shadow_top = theme.popup_shadow_top().max(0) as u32;
        let shadow_bottom = theme.popup_shadow_bottom().max(0) as u32;
        let gaps_out = theme.gaps_out.round().max(0.0) as u32;

        let (pad_left, pad_right) = match geom.align {
            PopupAlign::Center => (shadow_ext, shadow_ext),
            PopupAlign::Right => (shadow_ext, gaps_out),
        };
        let surface_w = geom.card_width + pad_left + pad_right;
        let surface_h = geom.card_height + shadow_top + shadow_bottom;

        // 顶部阴影覆盖状态栏，鼠标事件应由下方的模块接收。
        if let Ok(region) = Region::new(compositor) {
            region.add(
                pad_left as i32,
                shadow_top as i32,
                geom.card_width as i32,
                geom.card_height as i32,
            );
            card.wl_surface().set_input_region(Some(region.wl_region()));
        }
        let anchor = match geom.align {
            PopupAlign::Center => Anchor::TOP,
            PopupAlign::Right => Anchor::TOP | Anchor::RIGHT,
        };
        card.set_anchor(anchor);
        card.set_size(surface_w, surface_h);
        let top_margin = (theme.bar_height + gaps_out as i32 - shadow_top as i32).max(0);
        card.set_margin(top_margin, 0, 0, 0);
        (surface_w, surface_h)
    }

    fn sync_popup_state(&mut self) {
        let desired = self.app.active_panel();
        match (desired, self.popup.as_mut()) {
            (None, Some(_)) => {
                // Destroy surfaces and release shm + Offscreen buffers immediately when closed!
                self.popup = None;
                self.ctx.input.pointer = None;
                self.ctx.input.down = false;
                self.needs_redraw = false;
            }
            (Some((id, geom)), Some(cur)) if cur.panel_id == id => {
                if cur.geom != geom {
                    cur.geom = geom;
                    (cur.surface_width, cur.surface_height) =
                        Self::place_card(&self.theme, &self.compositor_state, &cur.card, geom);
                }
                self.needs_redraw = true;
            }
            (Some((id, geom)), _) => {
                // Tear down any previous popup and open the requested one.
                self.popup = None;
                self.open_popup(id, geom);
            }
            (None, None) => {}
        }
    }

    fn open_popup(&mut self, panel_id: String, geom: PopupGeometry) {
        let qh = self.qh.clone();

        // 1. Backdrop surface (1x1 transparent buffer scaled to full screen via wp_viewport)
        let backdrop_surface = self.compositor_state.create_surface(&qh);
        let backdrop_viewport = self
            .viewporter
            .as_ref()
            .map(|vp| vp.get_viewport(&backdrop_surface, &qh, ()));
        let backdrop = self.layer_shell.create_layer_surface(
            &qh,
            backdrop_surface,
            Layer::Overlay,
            Some("omarchy-waybar-backdrop"),
            None,
        );
        backdrop.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        backdrop.set_exclusive_zone(-1);
        backdrop.set_margin(self.theme.bar_height.max(0), 0, 0, 0);
        backdrop.set_keyboard_interactivity(KeyboardInteractivity::None);
        backdrop.commit();

        let card_surface = self.compositor_state.create_surface(&qh);
        let card = self.layer_shell.create_layer_surface(
            &qh,
            card_surface,
            Layer::Overlay,
            Some("omarchy-waybar-panel"),
            None,
        );
        let (surface_w, surface_h) =
            Self::place_card(&self.theme, &self.compositor_state, &card, geom);
        card.set_exclusive_zone(-1);
        card.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
        card.commit();

        self.popup = Some(ActivePopup {
            panel_id,
            geom,
            backdrop,
            backdrop_viewport,
            backdrop_pool: None,
            card,
            card_pool: None,
            card_configured: false,
            frame_pending: false,
            surface_width: surface_w,
            surface_height: surface_h,
            scale: 1.0,
            offscreen: None,
            opened_at: Instant::now(),
            focus_settled: false,
        });
        self.needs_redraw = true;
    }

    fn render_card_if_open(&mut self) {
        let Some(popup) = self.popup.as_mut() else {
            return;
        };
        if !popup.card_configured || popup.surface_width == 0 || popup.surface_height == 0 {
            return;
        }

        // Settle keyboard interactivity after 75ms
        if !popup.focus_settled && popup.opened_at.elapsed() >= Duration::from_millis(75) {
            popup.focus_settled = true;
            popup
                .card
                .set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
            popup.card.commit();
        }

        let phys_w = (popup.surface_width as f32 * popup.scale).round() as u32;
        let phys_h = (popup.surface_height as f32 * popup.scale).round() as u32;
        let need_new = popup
            .offscreen
            .as_ref()
            .map(|o| {
                let s = o.snapshot();
                s.width != phys_w || s.height != phys_h
            })
            .unwrap_or(true);

        if need_new {
            let fonts = self.theme.font_set();
            if let Ok(target) = Offscreen::with_fonts(
                popup.surface_width as f32,
                popup.surface_height as f32,
                popup.scale,
                &fonts,
            ) {
                popup.offscreen = Some(target.transparent(true));
            }
            let pool_size = (phys_w as usize * phys_h as usize * 4 * 2).max(4096);
            popup.card_pool = SlotPool::new(pool_size, &self.shm).ok();
        }

        let (Some(offscreen), Some(pool)) = (popup.offscreen.as_mut(), popup.card_pool.as_mut())
        else {
            return;
        };

        let output = self.ctx.frame(offscreen, &mut self.app);

        // Check if UI closed or switched panel during `App::ui`
        let desired = self.app.active_panel();
        if let Some((id, geom)) = &desired
            && *id == popup.panel_id && *geom != popup.geom
        {
            self.sync_popup_state();
            return;
        }
        if desired.as_ref().map(|(id, _)| id.as_str()) != Some(popup.panel_id.as_str()) {
            let updates = std::iter::once(&popup.panel_id)
                .chain(desired.as_ref().map(|(id, _)| id))
                .filter_map(|id| self.app.current_bar_line(id).map(|line| (id.clone(), line)))
                .collect();
            self.broadcast(updates);
            self.sync_popup_state();
            return;
        }

        if output.damaged > 0.0 || self.needs_redraw {
            let snap = offscreen.snapshot();
            let stride = (snap.width * 4) as i32;
            if let Ok((buffer, canvas)) = pool.create_buffer(
                snap.width as i32,
                snap.height as i32,
                stride,
                wl_shm::Format::Argb8888,
            ) {
                let src = bytemuck_u32_to_u8(&snap.pixels);
                let len = canvas.len().min(src.len());
                canvas[..len].copy_from_slice(&src[..len]);

                let surface = popup.card.wl_surface();
                surface.set_buffer_scale(popup.scale.round().max(1.0) as i32);
                let _ = buffer.attach_to(surface);
                surface.damage_buffer(0, 0, snap.width as i32, snap.height as i32);
                if output.repaint && !popup.frame_pending {
                    popup.frame_pending = true;
                    surface.frame(&self.qh, surface.clone());
                }
                surface.commit();
            }
        }
        self.needs_redraw = output.repaint && !popup.frame_pending;
    }

    fn accept_ipc_clients(&mut self) {
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(true);
                    let id = self.next_client_id;
                    self.next_client_id += 1;
                    self.clients.insert(
                        id,
                        ClientConn {
                            stream,
                            read_buf: Vec::with_capacity(256),
                            watched_module: None,
                        },
                    );
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
    }

    fn poll_ipc_clients(&mut self) {
        let ids: Vec<u64> = self.clients.keys().copied().collect();
        let mut to_remove = Vec::new();
        let mut pending_cmds: Vec<(u64, IpcRequest)> = Vec::new();

        for cid in ids {
            let Some(client) = self.clients.get_mut(&cid) else {
                continue;
            };
            let mut tmp = [0u8; 1024];
            loop {
                match client.stream.read(&mut tmp) {
                    Ok(0) => {
                        to_remove.push(cid);
                        break;
                    }
                    Ok(n) => client.read_buf.extend_from_slice(&tmp[..n]),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => {
                        to_remove.push(cid);
                        break;
                    }
                }
            }
            while let Some(pos) = client.read_buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = client.read_buf.drain(..=pos).collect();
                if let Ok(req) = serde_json::from_slice::<IpcRequest>(&line) {
                    pending_cmds.push((cid, req));
                }
            }
        }

        for cid in to_remove {
            self.clients.remove(&cid);
        }

        for (cid, req) in pending_cmds {
            match req {
                IpcRequest::Watch { module } => {
                    let Some(line) = self.app.current_bar_line(&module) else {
                        self.clients.remove(&cid);
                        continue;
                    };
                    if let Some(client) = self.clients.get_mut(&cid) {
                        client.watched_module = Some(module);
                        if client.stream.write_all(line.as_bytes()).is_err() {
                            self.clients.remove(&cid);
                        }
                    }
                }
                IpcRequest::Cmd { action, arg } => {
                    let updates = self.app.handle_command(&action, &arg);
                    self.broadcast(updates);
                    if let Some(client) = self.clients.get_mut(&cid) {
                        let _ = client.stream.write_all(b"{\"ok\":true}\n");
                    }
                    self.clients.remove(&cid);
                    self.sync_popup_state();
                }
            }
        }
    }
}

fn bytemuck_u32_to_u8(slice: &[u32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(slice.as_ptr().cast::<u8>(), std::mem::size_of_val(slice)) }
}

pub fn run_daemon<A: DaemonApp + 'static>(
    theme: OmarchyTheme,
    app: A,
    event_rx: Channel<A::Event>,
) -> Result<(), String> {
    let sock_path = socket_path();
    let _ = fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path)
        .map_err(|e| format!("Failed to bind {}: {e}", sock_path.display()))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("set_nonblocking failed: {e}"))?;

    let conn = Connection::connect_to_env().map_err(|e| format!("Wayland connect failed: {e}"))?;
    let (globals, event_queue) =
        registry_queue_init(&conn).map_err(|e| format!("Wayland registry failed: {e}"))?;
    let qh = event_queue.handle();

    let compositor_state = CompositorState::bind(&globals, &qh)
        .map_err(|e| format!("wl_compositor unavailable: {e}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh)
        .map_err(|e| format!("wlr-layer-shell unavailable: {e}"))?;
    let viewporter = globals.bind::<WpViewporter, _, _>(&qh, 1..=1, ()).ok();
    let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm unavailable: {e}"))?;

    let ctx = Context::new(theme.to_cpui_theme());
    let mut host = DaemonHost {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        compositor_state,
        layer_shell,
        viewporter,
        shm,
        qh: qh.clone(),
        keyboard: None,
        pointer: None,
        theme,
        ctx,
        popup: None,
        needs_redraw: false,
        listener: listener.try_clone().map_err(|e| e.to_string())?,
        next_client_id: 1,
        clients: HashMap::new(),
        app,
    };

    let mut event_loop: EventLoop<DaemonHost<A>> =
        EventLoop::try_new().map_err(|e| format!("calloop init failed: {e}"))?;
    let handle = event_loop.handle();

    WaylandSource::new(conn, event_queue)
        .insert(handle.clone())
        .map_err(|e| format!("WaylandSource insert failed: {e:?}"))?;

    // Accept new IPC connections cleanly via epoll
    let _ = handle.insert_source(
        Generic::new(listener, Interest::READ, Mode::Level),
        |_, _, state| {
            state.accept_ipc_clients();
            state.poll_ipc_clients();
            Ok(PostAction::Continue)
        },
    );

    // Background worker events
    let _ = handle.insert_source(event_rx, |ev, _, state| {
        if let calloop::channel::Event::Msg(msg) = ev {
            let redraw = state.popup.is_some() && state.app.popup_needs_redraw(Some(&msg));
            let updates = state.app.handle_event(msg);
            state.broadcast(updates);
            if redraw {
                state.sync_popup_state();
            }
        }
    });

    // 1-second timer for clock ticks & countdown updates
    let _ = handle.insert_source(Timer::from_duration(Duration::from_secs(1)), |_, _, state| {
        let updates = state.app.on_tick();
        state.broadcast(updates);
        if state.popup.is_some() && state.app.popup_needs_redraw(None) {
            state.needs_redraw = true;
        }
        TimeoutAction::ToDuration(Duration::from_secs(1))
    });

    loop {
        let timeout = if host.popup.is_some() {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(100)
        };
        event_loop
            .dispatch(Some(timeout), &mut host)
            .map_err(|e| format!("event loop error: {e}"))?;

        host.poll_ipc_clients();
        if host.needs_redraw && host.popup.is_some() {
            host.render_card_if_open();
        }
    }
}

impl<A: DaemonApp> CompositorHandler for DaemonHost<A> {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        if let Some(p) = self.popup.as_mut() {
            if surface == p.card.wl_surface() {
                p.scale = new_factor.max(1) as f32;
                self.needs_redraw = true;
            }
        }
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: wl_output::Transform,
    ) {
    }

    fn frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        if let Some(popup) = self.popup.as_mut()
            && surface == popup.card.wl_surface()
        {
            popup.frame_pending = false;
            self.needs_redraw = true;
        }
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_surface::WlSurface,
        _: &wl_output::WlOutput,
    ) {
    }
}

impl<A: DaemonApp> OutputHandler for DaemonHost<A> {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl<A: DaemonApp> LayerShellHandler for DaemonHost<A> {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        let updates = self.app.close_panel();
        self.broadcast(updates);
        self.sync_popup_state();
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let Some(popup) = self.popup.as_mut() else {
            return;
        };
        if layer.wl_surface() == popup.backdrop.wl_surface() {
            let w = configure.new_size.0.max(1) as i32;
            let h = configure.new_size.1.max(1) as i32;
            if let Some(vp) = popup.backdrop_viewport.as_ref() {
                vp.set_destination(w, h);
            }
            if let Ok(region) = Region::new(&self.compositor_state) {
                region.add(0, 0, w, h);
                popup
                    .backdrop
                    .wl_surface()
                    .set_input_region(Some(region.wl_region()));
            }
            let pool = popup
                .backdrop_pool
                .get_or_insert_with(|| SlotPool::new(4096, &self.shm).expect("backdrop shm"));
            if let Ok((buffer, canvas)) = pool.create_buffer(1, 1, 4, wl_shm::Format::Argb8888) {
                canvas[..4].fill(0);
                let surf = popup.backdrop.wl_surface();
                let _ = buffer.attach_to(surf);
                surf.damage_buffer(0, 0, 1, 1);
                surf.commit();
            }
        } else if layer.wl_surface() == popup.card.wl_surface() {
            if configure.new_size.0 > 0 {
                popup.surface_width = configure.new_size.0;
            }
            if configure.new_size.1 > 0 {
                popup.surface_height = configure.new_size.1;
            }
            popup.card_configured = true;
            self.needs_redraw = true;
            self.render_card_if_open();
        }
    }
}

impl<A: DaemonApp> SeatHandler for DaemonHost<A> {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seat_state
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard && self.keyboard.is_none() {
            if let Ok(kb) = self.seat_state.get_keyboard(qh, &seat, None) {
                self.keyboard = Some(kb);
            }
        }
        if capability == Capability::Pointer && self.pointer.is_none() {
            if let Ok(ptr) = self.seat_state.get_pointer(qh, &seat) {
                self.pointer = Some(ptr);
            }
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: wl_seat::WlSeat,
        capability: Capability,
    ) {
        if capability == Capability::Keyboard {
            if let Some(kb) = self.keyboard.take() {
                kb.release();
            }
        }
        if capability == Capability::Pointer {
            if let Some(ptr) = self.pointer.take() {
                ptr.release();
            }
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}

impl<A: DaemonApp> KeyboardHandler for DaemonHost<A> {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: &wl_surface::WlSurface,
        _: u32,
    ) {
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if self.popup.is_none() {
            return;
        }
        match event.keysym {
            Keysym::Escape => self.ctx.input.push_key(Key::Escape),
            Keysym::Tab | Keysym::ISO_Left_Tab => self.ctx.input.push_key(Key::Tab),
            Keysym::Return | Keysym::KP_Enter => self.ctx.input.push_key(Key::Enter),
            Keysym::BackSpace => self.ctx.input.push_key(Key::Backspace),
            Keysym::Delete => self.ctx.input.push_key(Key::Delete),
            Keysym::Left => self.ctx.input.push_key(Key::Left),
            Keysym::Right => self.ctx.input.push_key(Key::Right),
            Keysym::Up => self.ctx.input.push_key(Key::Up),
            Keysym::Down => self.ctx.input.push_key(Key::Down),
            Keysym::Home => self.ctx.input.push_key(Key::Home),
            Keysym::End => self.ctx.input.push_key(Key::End),
            Keysym::space => self.ctx.input.push_key(Key::Space),
            _ => {
                if let Some(txt) = event.utf8 {
                    if !txt.is_empty() && !txt.chars().all(char::is_control) {
                        self.ctx.input.text.push_str(&txt);
                    }
                }
            }
        }
        self.needs_redraw = true;
        self.render_card_if_open();
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: u32,
    ) {
        self.ctx.input.shift = modifiers.shift;
        self.ctx.input.command = modifiers.ctrl;
    }
}

impl<A: DaemonApp> PointerHandler for DaemonHost<A> {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        let Some(backdrop_id) = self.popup.as_ref().map(|p| p.backdrop.wl_surface().clone()) else {
            return;
        };
        let mut dirty = false;
        for event in events {
            let is_backdrop = event.surface == backdrop_id;
            let pos = (event.position.0 as f32, event.position.1 as f32);
            match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    if !is_backdrop {
                        self.ctx.input.pointer = Some(pos);
                        dirty = true;
                    }
                }
                PointerEventKind::Leave { .. } => {
                    if !is_backdrop {
                        self.ctx.input.pointer = None;
                        dirty = true;
                    }
                }
                PointerEventKind::Press { button, .. } => {
                    if is_backdrop {
                        let updates = self.app.close_panel();
                        self.broadcast(updates);
                        self.sync_popup_state();
                        return;
                    }
                    self.ctx.input.pointer = Some(pos);
                    match button {
                        BTN_LEFT => {
                            self.ctx.input.pressed = true;
                            self.ctx.input.down = true;
                        }
                        BTN_RIGHT => self.ctx.input.secondary = true,
                        BTN_MIDDLE => {
                            self.ctx.input.middle_pressed = true;
                            self.ctx.input.middle_down = true;
                        }
                        _ => {}
                    }
                    dirty = true;
                }
                PointerEventKind::Release { button, .. } => {
                    if !is_backdrop {
                        self.ctx.input.pointer = Some(pos);
                        match button {
                            BTN_LEFT => {
                                self.ctx.input.released = true;
                                self.ctx.input.down = false;
                            }
                            BTN_MIDDLE => {
                                self.ctx.input.middle_released = true;
                                self.ctx.input.middle_down = false;
                            }
                            _ => {}
                        }
                        dirty = true;
                    }
                }
                PointerEventKind::Axis {
                    vertical,
                    horizontal,
                    ..
                } => {
                    if !is_backdrop {
                        if vertical.absolute != 0.0 {
                            self.ctx.input.scroll += vertical.absolute as f32;
                            dirty = true;
                        }
                        if horizontal.absolute != 0.0 {
                            self.ctx.input.scroll_x += horizontal.absolute as f32;
                            dirty = true;
                        }
                    }
                }
            }
        }
        if dirty {
            self.needs_redraw = true;
            self.render_card_if_open();
        }
    }
}

impl<A: DaemonApp> ShmHandler for DaemonHost<A> {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl<A: DaemonApp> ProvidesRegistryState for DaemonHost<A> {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    smithay_client_toolkit::registry_handlers![OutputState, SeatState];
}

delegate_compositor!(@<A: DaemonApp> DaemonHost<A>);
delegate_output!(@<A: DaemonApp> DaemonHost<A>);
delegate_shm!(@<A: DaemonApp> DaemonHost<A>);
delegate_seat!(@<A: DaemonApp> DaemonHost<A>);
delegate_keyboard!(@<A: DaemonApp> DaemonHost<A>);
delegate_pointer!(@<A: DaemonApp> DaemonHost<A>);
delegate_layer!(@<A: DaemonApp> DaemonHost<A>);
delegate_registry!(@<A: DaemonApp> DaemonHost<A>);
delegate_noop!(@<A: DaemonApp> DaemonHost<A>: ignore WpViewporter);
delegate_noop!(@<A: DaemonApp> DaemonHost<A>: ignore WpViewport);
