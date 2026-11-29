#!/bin/sh
set -eu

fail() {
  printf '%s\n' "$1" >&2
  exit 1
}

usage() {
  fail 'usage: default-mail.sh on <plugin-dir> | off | status'
}

mailto_default() {
  command -v xdg-mime >/dev/null 2>&1 || return 0
  xdg-mime query default x-scheme-handler/mailto 2>/dev/null || true
}

case "${1:-}" in
  on)
    [ "$#" -eq 2 ] || usage
    plugin_dir=$(cd "$2" && pwd)
    sh "$plugin_dir/scripts/register-mailto.sh" "$plugin_dir" --claim-default
    printf '%s\n' 'Omamail is now the default mail client.'
    ;;
  off)
    [ "$#" -eq 1 ] || usage
    list="${XDG_CONFIG_HOME:-${HOME:?}/.config}/mimeapps.list"
    [ ! -f "$list" ] || sed -i '/^x-scheme-handler\/mailto=omamail\.desktop;*$/d' "$list"
    printf '%s\n' 'Omamail is no longer the default mail client.'
    ;;
  status)
    [ "$#" -eq 1 ] || usage
    if [ "$(mailto_default)" = omamail.desktop ]; then
      printf '%s\n' default
    else
      printf '%s\n' not-default
    fi
    ;;
  *) usage ;;
esac
