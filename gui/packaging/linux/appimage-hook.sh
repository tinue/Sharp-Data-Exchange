# The AppImage's launch hook: linuxdeploy's AppRun (bash, set -e) sources
# every file in AppDir/apprun-hooks before it starts AppRun.wrapped, the
# app, with $this_dir set to the AppDir. It replaces linuxdeploy-plugin-qt's
# hook, whose gtk2 theme Qt 6 does not have and which overrides a theme
# the session names.
# shellcheck shell=bash disable=SC2154 # this_dir is AppRun's

# The libraries linuxdeploy leaves out on purpose (the graphics stack's
# libOpenGL.so.0 among them) come from the system. Without one the loader
# stops with a message only a terminal shows; name the missing library and
# the package that brings it instead, in a dialog when there is no terminal.
sde_missing=""
if command -v ldd > /dev/null 2>&1; then
    sde_missing=$(ldd "$this_dir/AppRun.wrapped" 2> /dev/null \
        | sed -n 's/^[[:space:]]*\([^[:space:]]*\) => not found.*/\1/p' | sort -u) || true
fi
if [ -n "$sde_missing" ]; then
    sde_app=$(basename "$(readlink -f "$this_dir/AppRun.wrapped")")
    sde_os=""
    if [ -r /etc/os-release ]; then
        # shellcheck disable=SC1091 # the running system's
        sde_os=$(. /etc/os-release && echo "$ID $ID_LIKE")
    fi
    sde_packages=""
    sde_install=""
    for sde_lib in $sde_missing; do
        sde_package=""
        case "$sde_lib:$sde_os" in
            libOpenGL.so.0:*debian*|libOpenGL.so.0:*ubuntu*) sde_package=libopengl0; sde_install="sudo apt install" ;;
            libOpenGL.so.0:*fedora*|libOpenGL.so.0:*rhel*)   sde_package=libglvnd-opengl; sde_install="sudo dnf install" ;;
            libOpenGL.so.0:*arch*)                           sde_package=libglvnd; sde_install="sudo pacman -S" ;;
            libOpenGL.so.0:*suse*)                           sde_package=libOpenGL0; sde_install="sudo zypper install" ;;
        esac
        if [ -n "$sde_package" ]; then sde_packages="$sde_packages $sde_package"; fi
    done
    sde_message="$sde_app cannot start: the system lacks $(printf '%s' "$sde_missing" | tr '\n' ',' | sed 's/,/, /g')."
    if [ -n "$sde_packages" ]; then
        sde_message="$sde_message

Install it with:
$sde_install$sde_packages"
    else
        sde_message="$sde_message

Install the system package that provides it, then start $sde_app again."
    fi
    echo "$sde_message" >&2
    # Started from the desktop, nobody sees stderr.
    if [ ! -t 2 ]; then
        if command -v zenity > /dev/null 2>&1; then
            zenity --error --no-markup --title="$sde_app" --text="$sde_message" 2> /dev/null || true
        elif command -v kdialog > /dev/null 2>&1; then
            kdialog --title "$sde_app" --error "$sde_message" 2> /dev/null || true
        elif command -v notify-send > /dev/null 2>&1; then
            notify-send "$sde_app" "$sde_message" 2> /dev/null || true
        fi
    fi
    exit 127
fi
unset sde_missing

# Qt loads a platform theme only when QT_QPA_PLATFORMTHEME names one: gtk3
# (the desktop's palette, dark or light, and its dialogs) unless the session
# names its own (Raspberry Pi OS's PIXEL sets qt5ct, which the bundled
# qt6ct plugin answers to).
export QT_QPA_PLATFORMTHEME="${QT_QPA_PLATFORMTHEME:-gtk3}"
