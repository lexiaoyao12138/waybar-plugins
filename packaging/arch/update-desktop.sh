#!/usr/bin/env bash
set -euo pipefail
export PATH=/usr/bin:/usr/sbin

revision=${1:?缺少发布提交号}
name=waybar-plugins-lexiaoyao
store=/var/lib/lexiaoyao-release
daemon=omarchy-waybar.service
bar=omarchy-waybar-niri.service
runtime=${XDG_RUNTIME_DIR:?缺少用户会话目录}
preview=$runtime/omarchy-waybar-quota-preview

fail() {
    printf '桌面更新失败，%s\n' "$1" >&2
    exit 1
}

[[ $revision =~ ^[0-9a-f]{40}$ && $(git rev-parse HEAD) == "$revision" ]] || fail "源码提交已变化"
shopt -s nullglob
packages=("$store/waybar-plugins/$revision/$name"-*.g"${revision:0:7}"-*-x86_64.pkg.tar.zst)
(( ${#packages[@]} == 1 )) || fail "未找到唯一匹配的正式包"
pkg=${packages[0]}
cmp -s "$pkg" "$store/current/${pkg##*/}" || fail "当前发布索引与目标包不一致"
gpg --batch --homedir /etc/pacman.d/gnupg --lock-never --no-auto-check-trustdb \
    --no-auto-key-retrieve --status-fd 1 --verify "$pkg.sig" "$pkg" 2>/dev/null |
    grep -F 'VALIDSIG 13DFCA138EB5885CD53F7F5F8A63F2E3DC5EB915 ' >/dev/null || fail "软件包签名验证失败"
version=$(pacman -Qp "$pkg")
[[ $version == "$name "* ]] || fail "软件包名称不符"
installed=$(pacman -Q "$name" 2>/dev/null || true)
if [[ $installed != "$version" ]]; then
    if [[ -n $installed && $(vercmp "${installed#* }" "${version#* }") == 1 ]]; then
        fail "本机已安装更高版本"
    fi
    sudo pacman -U --noconfirm "$pkg"
fi
[[ $(pacman -Q "$name") == "$version" ]] || fail "系统安装版本不符"
cmp /usr/bin/omarchy-waybar <(bsdtar -xOf "$pkg" usr/bin/omarchy-waybar) || fail "插件程序与正式包不一致"

[[ ! -L $preview ]] || fail "预览目录为符号链接"
for unit in "$daemon" "$bar"; do
    override="$runtime/systemd/user/$unit.d/zzzzz-quota-preview.conf"
    [[ -f $override ]] || continue
    grep -Fq "$preview/" "$override" || fail "预览覆盖指向未知路径，保留 $override"
    unlink "$override"
done

systemctl --user daemon-reload
systemctl --user restart "$daemon"
systemctl --user restart "$bar"

check_service() {
    local pid
    systemctl --user is-active --quiet "$1" || fail "$1 未运行"
    pid=$(systemctl --user show "$1" -p MainPID --value)
    [[ /proc/$pid/exe -ef $2 ]] || fail "$1 未使用 $2"
}
check_service "$daemon" /usr/bin/omarchy-waybar
check_service "$bar" /usr/bin/waybar

if [[ -d $preview ]]; then
    for file in omarchy-waybar preview.conf waybar.jsonc bar.conf new previous; do
        if [[ -f $preview/$file ]]; then
            unlink "$preview/$file"
        fi
    done
    rmdir --ignore-fail-on-non-empty "$preview"
fi
printf '桌面已更新至 %s，插件服务和 Waybar 已重启。\n' "$version"
