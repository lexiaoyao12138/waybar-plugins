use std::time::{Duration, Instant};

use calloop::EventLoop;
use calloop::timer::{TimeoutAction, Timer};
use cpui::{App, Context, Key, Offscreen};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState};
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
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_shm, wl_surface};
use wayland_client::{Connection, QueueHandle};

use crate::theme::OmarchyTheme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupAlign {
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupGeometry {
    pub card_width: u32,
    pub card_height: u32,
    pub align: PopupAlign,
}

/// Trait extending `cpui::App` for Layer-Shell popup apps that can request dismissal.
pub trait PopupApp: App {
    fn should_close(&self) -> bool;
    fn request_close(&mut self);
}

pub struct LayerShellHost<A: PopupApp> {
    registry_state: RegistryState,
    seat_state: SeatState,
    output_state: OutputState,
    #[allow(dead_code)]
    compositor_state: CompositorState,
    shm: Shm,

    // Fullscreen transparent backdrop (1x1 pixel buffer) for click-outside-to-dismiss.
    backdrop: LayerSurface,
    backdrop_pool: Option<SlotPool>,
    backdrop_configured: bool,

    // Card-sized CPUI surface (card + shadow extent only -> ~15x smaller than fullscreen on 4K).
    card: LayerSurface,
    card_pool: Option<SlotPool>,
    card_configured: bool,

    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    pointer_on_backdrop: bool,

    theme: OmarchyTheme,
    surface_width: u32,
    surface_height: u32,
    scale: f32,
    exit: bool,
    needs_redraw: bool,

    ctx: Context,
    offscreen: Option<Offscreen>,
    app: A,
    first_frame_logged: bool,
    started_at: Instant,
}

impl<A: PopupApp> LayerShellHost<A> {
    fn ensure_card_targets(&mut self) {
        if self.surface_width == 0 || self.surface_height == 0 {
            return;
        }
        let phys_w = (self.surface_width as f32 * self.scale).round() as u32;
        let phys_h = (self.surface_height as f32 * self.scale).round() as u32;
        let need_new = self
            .offscreen
            .as_ref()
            .map(|o| {
                let s = o.snapshot();
                s.width != phys_w || s.height != phys_h
            })
            .unwrap_or(true);

        if need_new {
            let fonts = self.theme.font_set();
            match Offscreen::with_fonts(
                self.surface_width as f32,
                self.surface_height as f32,
                self.scale,
                &fonts,
            ) {
                Ok(target) => {
                    self.offscreen = Some(target.transparent(true));
                }
                Err(e) => {
                    eprintln!("cpui Offscreen init failed: {e}");
                }
            }
            let pool_size = (phys_w as usize * phys_h as usize * 4 * 2).max(4096);
            self.card_pool = SlotPool::new(pool_size, &self.shm).ok();
        }
    }

    fn commit_backdrop(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        // Single 1x1 transparent buffer stretched/tiled or minimal buffer — wait: wl_shm requires
        // buffer size matching surface unless wp_viewport is used, or we attach a tiny 1x1 buffer
        // when surface has no explicit size. With Anchor all-4 + size (0,0), compositors accept
        // an empty buffer or exact-size buffer. Let's check exact-size? No: a 1x1 buffer with
        // size(0,0) works on Niri? To be 100% protocol-compliant without wp_viewport, we can
        // allocate a 1-row stride? No, Wayland requires height * stride bytes. Let's use a 1x1
        // buffer ONLY if wp_viewport is bound, otherwise skip backdrop buffer? No, a surface
        // without a buffer isn't mapped!
        // For PoC simplicity: attach a 1x1 transparent buffer if compositor accepts, or minimal.
        let pool = self
            .backdrop_pool
            .get_or_insert_with(|| SlotPool::new(4096, &self.shm).expect("backdrop shm pool"));
        if let Ok((buffer, canvas)) = pool.create_buffer(1, 1, 4, wl_shm::Format::Argb8888) {
            canvas[..4].fill(0);
            let surface = self.backdrop.wl_surface();
            let _ = buffer.attach_to(surface);
            surface.damage_buffer(0, 0, 1, 1);
            surface.commit();
        }
    }

    fn render_card_frame(&mut self, qh: &QueueHandle<Self>) {
        if !self.card_configured || self.surface_width == 0 || self.surface_height == 0 {
            return;
        }
        self.ensure_card_targets();
        let (Some(offscreen), Some(pool)) = (self.offscreen.as_mut(), self.card_pool.as_mut())
        else {
            return;
        };

        let output = self.ctx.frame(offscreen, &mut self.app);
        if self.app.should_close() {
            self.exit = true;
            return;
        }

        if output.damaged > 0.0 || !self.first_frame_logged {
            let snap = offscreen.snapshot();
            let stride = (snap.width * 4) as i32;
            if let Ok((buffer, canvas)) = pool.create_buffer(
                snap.width as i32,
                snap.height as i32,
                stride,
                wl_shm::Format::Argb8888,
            ) {
                let src_bytes = bytemuck_u32_to_u8(&snap.pixels);
                let len = canvas.len().min(src_bytes.len());
                canvas[..len].copy_from_slice(&src_bytes[..len]);

                let surface = self.card.wl_surface();
                surface.set_buffer_scale(self.scale.round().max(1.0) as i32);
                let _ = buffer.attach_to(surface);
                surface.damage_buffer(0, 0, snap.width as i32, snap.height as i32);
                if output.repaint {
                    surface.frame(qh, surface.clone());
                }
                surface.commit();

                if !self.first_frame_logged {
                    self.first_frame_logged = true;
                    let ms = self.started_at.elapsed().as_secs_f64() * 1000.0;
                    eprintln!(
                        "[poc] first frame presented in {ms:.1} ms (card {}x{} @ scale {})",
                        snap.width, snap.height, self.scale
                    );
                }
            }
        }

        self.needs_redraw = output.repaint;
    }
}

fn bytemuck_u32_to_u8(slice: &[u32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(slice.as_ptr().cast::<u8>(), std::mem::size_of_val(slice)) }
}

pub fn run_popup_once<A: PopupApp + 'static>(
    theme: OmarchyTheme,
    geom: PopupGeometry,
    app: A,
) -> Result<(), String> {
    let started_at = Instant::now();
    let conn = Connection::connect_to_env().map_err(|e| format!("Wayland connect failed: {e}"))?;
    let (globals, event_queue) =
        registry_queue_init(&conn).map_err(|e| format!("Wayland registry failed: {e}"))?;
    let qh = event_queue.handle();

    let compositor_state = CompositorState::bind(&globals, &qh)
        .map_err(|e| format!("wl_compositor unavailable: {e}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh)
        .map_err(|e| format!("wlr-layer-shell unavailable: {e}"))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| format!("wl_shm unavailable: {e}"))?;

    // 1. Backdrop surface (underneath card on Overlay layer)
    let backdrop_surface = compositor_state.create_surface(&qh);
    let backdrop = layer_shell.create_layer_surface(
        &qh,
        backdrop_surface,
        Layer::Overlay,
        Some("omarchy-waybar-backdrop"),
        None,
    );
    backdrop.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
    backdrop.set_exclusive_zone(-1);
    backdrop.set_margin(theme.bar_height.max(0), 0, 0, 0);
    backdrop.set_keyboard_interactivity(KeyboardInteractivity::None);
    backdrop.commit();

    // 2. Card surface (exact card + shadow padding dimensions!)
    let shadow_ext = theme.popup_shadow_extent() as u32;
    let shadow_top = theme.popup_shadow_top().max(0) as u32;
    let shadow_bottom = (theme.popup_shadow_extent() + theme.popup_shadow_offset_y as i32).max(0) as u32;
    let surface_w = geom.card_width + shadow_ext * 2;
    let surface_h = geom.card_height + shadow_top + shadow_bottom;

    let card_surface = compositor_state.create_surface(&qh);
    let card = layer_shell.create_layer_surface(
        &qh,
        card_surface,
        Layer::Overlay,
        Some("omarchy-waybar-panel"),
        None,
    );
    let anchor = match geom.align {
        PopupAlign::Center => Anchor::TOP,
        PopupAlign::Right => Anchor::TOP | Anchor::RIGHT,
    };
    card.set_anchor(anchor);
    card.set_size(surface_w, surface_h);
    card.set_exclusive_zone(-1);
    let top_margin = (theme.bar_height + theme.gaps_out as i32 - shadow_top as i32).max(0);
    let right_margin = match geom.align {
        PopupAlign::Center => 0,
        PopupAlign::Right => (theme.gaps_out as i32 - shadow_ext as i32).max(0),
    };
    card.set_margin(top_margin, right_margin, 0, 0);
    card.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
    card.commit();

    let ctx = Context::new(theme.to_cpui_theme());
    let mut host = LayerShellHost {
        registry_state: RegistryState::new(&globals),
        seat_state: SeatState::new(&globals, &qh),
        output_state: OutputState::new(&globals, &qh),
        compositor_state,
        shm,
        backdrop,
        backdrop_pool: None,
        backdrop_configured: false,
        card,
        card_pool: None,
        card_configured: false,
        keyboard: None,
        pointer: None,
        pointer_on_backdrop: false,
        theme,
        surface_width: surface_w,
        surface_height: surface_h,
        scale: 1.0,
        exit: false,
        needs_redraw: true,
        ctx,
        offscreen: None,
        app,
        first_frame_logged: false,
        started_at,
    };

    let mut event_loop: EventLoop<LayerShellHost<A>> =
        EventLoop::try_new().map_err(|e| format!("calloop init failed: {e}"))?;
    let handle = event_loop.handle();

    WaylandSource::new(conn, event_queue)
        .insert(handle.clone())
        .map_err(|e| format!("WaylandSource insert failed: {e:?}"))?;

    let _ = handle.insert_source(Timer::from_duration(Duration::from_millis(75)), |_, _, state| {
        if !state.exit {
            state
                .card
                .set_keyboard_interactivity(KeyboardInteractivity::OnDemand);
            state.card.commit();
        }
        TimeoutAction::Drop
    });

    while !host.exit {
        event_loop
            .dispatch(Some(Duration::from_millis(16)), &mut host)
            .map_err(|e| format!("event loop error: {e}"))?;
        if host.needs_redraw && host.card_configured && !host.exit {
            host.render_card_frame(&qh);
        }
    }

    Ok(())
}

impl<A: PopupApp> CompositorHandler for LayerShellHost<A> {
    fn scale_factor_changed(
        &mut self,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        new_factor: i32,
    ) {
        if surface == self.card.wl_surface() {
            self.scale = new_factor.max(1) as f32;
            self.needs_redraw = true;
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
        qh: &QueueHandle<Self>,
        surface: &wl_surface::WlSurface,
        _: u32,
    ) {
        if surface == self.card.wl_surface() {
            self.render_card_frame(qh);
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

impl<A: PopupApp> OutputHandler for LayerShellHost<A> {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.output_state
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl<A: PopupApp> LayerShellHandler for LayerShellHost<A> {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.exit = true;
    }

    fn configure(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if layer.wl_surface() == self.backdrop.wl_surface() {
            self.backdrop_configured = true;
            self.commit_backdrop(configure.new_size.0.max(1), configure.new_size.1.max(1));
        } else if layer.wl_surface() == self.card.wl_surface() {
            if configure.new_size.0 > 0 {
                self.surface_width = configure.new_size.0;
            }
            if configure.new_size.1 > 0 {
                self.surface_height = configure.new_size.1;
            }
            self.card_configured = true;
            self.needs_redraw = true;
            self.render_card_frame(qh);
        }
    }
}

impl<A: PopupApp> SeatHandler for LayerShellHost<A> {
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

impl<A: PopupApp> KeyboardHandler for LayerShellHost<A> {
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
        qh: &QueueHandle<Self>,
        _: &wl_keyboard::WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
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
        self.render_card_frame(qh);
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

impl<A: PopupApp> PointerHandler for LayerShellHost<A> {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        _: &wl_pointer::WlPointer,
        events: &[PointerEvent],
    ) {
        let mut dirty = false;
        for event in events {
            let is_backdrop = &event.surface == self.backdrop.wl_surface();
            let pos = (event.position.0 as f32, event.position.1 as f32);
            match event.kind {
                PointerEventKind::Enter { .. } => {
                    self.pointer_on_backdrop = is_backdrop;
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
                PointerEventKind::Motion { .. } => {
                    if !is_backdrop {
                        self.ctx.input.pointer = Some(pos);
                        dirty = true;
                    }
                }
                PointerEventKind::Press { button, .. } => {
                    if is_backdrop {
                        self.app.request_close();
                        self.exit = true;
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
            self.render_card_frame(qh);
        }
    }
}

impl<A: PopupApp> ShmHandler for LayerShellHost<A> {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl<A: PopupApp> ProvidesRegistryState for LayerShellHost<A> {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry_state
    }
    smithay_client_toolkit::registry_handlers![OutputState, SeatState];
}

delegate_compositor!(@<A: PopupApp> LayerShellHost<A>);
delegate_output!(@<A: PopupApp> LayerShellHost<A>);
delegate_shm!(@<A: PopupApp> LayerShellHost<A>);
delegate_seat!(@<A: PopupApp> LayerShellHost<A>);
delegate_keyboard!(@<A: PopupApp> LayerShellHost<A>);
delegate_pointer!(@<A: PopupApp> LayerShellHost<A>);
delegate_layer!(@<A: PopupApp> LayerShellHost<A>);
delegate_registry!(@<A: PopupApp> LayerShellHost<A>);
