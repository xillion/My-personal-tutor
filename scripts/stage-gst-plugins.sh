#!/usr/bin/env bash
# Каталог-витрина плагинов GStreamer для AppImage (ADR-24, T-004.6).
#
# `bundleMediaFramework` заставляет linuxdeploy скопировать в AppImage все файлы из
# GSTREAMER_PLUGINS_DIR. Скрипт собирает туда только файлы белого списка ADR-24: AAC декодирует
# `faad` из plugins-bad, без FFmpeg/libav и Fraunhofer FDK. Печатает две строки для
# `>> "$GITHUB_ENV"` или `eval "$(scripts/stage-gst-plugins.sh <out-dir> | sed 's/^/export /')"`.
#
# Использование: scripts/stage-gst-plugins.sh <out-dir>
set -euo pipefail

# Белый список ADR-24 по порядку. Элемент ищется через `gst-inspect-1.0` (строка Filename);
# имя файла не хардкодится, потому что раскладка пакетов Fedora и Ubuntu различается.
# `typefindfunctions` — имя плагина: у него нет element factory, но `gst-inspect-1.0` по имени
# плагина печатает тот же блок `Filename`.
GST_ELEMENTS=(
  queue
  typefindfunctions
  playbin
  appsink
  audioconvert
  audioresample
  volume
  audiomixer
  alsasink
  qtdemux
  aacparse
  scaletempo
  autoaudiosink
  pulsesink
  interleave
  faad
)

# Подсказка пакета для сообщения о недостающем элементе (Fedora / Ubuntu).
plugin_hint() {
  case "$1" in
    queue)
      printf '%s' 'gstreamer1 (Fedora) or libgstreamer1.0-0 (Ubuntu)'
      ;;
    typefindfunctions | playbin | appsink | audioconvert | audioresample | volume | audiomixer)
      printf '%s' 'gstreamer1-plugins-base (Fedora) or gstreamer1.0-plugins-base (Ubuntu)'
      ;;
    alsasink)
      printf '%s' 'gstreamer1-plugins-base (Fedora) or gstreamer1.0-alsa (Ubuntu)'
      ;;
    qtdemux | aacparse | scaletempo | autoaudiosink | pulsesink | interleave)
      printf '%s' 'gstreamer1-plugins-good (Fedora) or gstreamer1.0-plugins-good (Ubuntu)'
      ;;
    faad)
      printf '%s' 'gstreamer1-plugins-bad-free (Fedora) or gstreamer1.0-plugins-bad (Ubuntu)'
      ;;
    *)
      printf '%s' 'the GStreamer plugins package that provides it'
      ;;
  esac
}

if [[ $# -ne 1 ]]; then
  echo 'usage: scripts/stage-gst-plugins.sh <out-dir>' >&2
  exit 2
fi

if ! command -v gst-inspect-1.0 > /dev/null 2>&1; then
  echo 'stage-gst-plugins: gst-inspect-1.0 not found (install gstreamer1-tools / gstreamer1.0-tools)' >&2
  exit 1
fi

out_dir=$1
mkdir -p "$out_dir"
out_dir=$(cd "$out_dir" && pwd -P)
plugins_dir="$out_dir/plugins"

# Сначала находим все файлы: при ошибке в stdout не должно быть ни одной строки.
declare -A seen=()
files=()
for element in "${GST_ELEMENTS[@]}"; do
  if ! inspect=$(gst-inspect-1.0 "$element" 2> /dev/null); then
    echo "stage-gst-plugins: element $element not found (install $(plugin_hint "$element"))" >&2
    exit 1
  fi

  file=
  while IFS= read -r line; do
    if [[ $line =~ ^[[:space:]]*Filename[[:space:]]+(.+)$ ]]; then
      file=${BASH_REMATCH[1]}
      break
    fi
  done <<< "$inspect"

  if [[ -z $file || ! -f $file ]]; then
    echo "stage-gst-plugins: element $element has no readable plugin file (${file:-no Filename line})" >&2
    exit 1
  fi

  base=${file##*/}
  if [[ -z ${seen[$base]:-} ]]; then
    seen[$base]=1
    files+=("$file")
  fi
done

# linuxdeploy видит только регулярные файлы: копируем с разыменованием симлинков.
# Повторный запуск заменяет каталог целиком.
rm -rf "$plugins_dir"
mkdir -p "$plugins_dir"
for file in "${files[@]}"; do
  cp -L -- "$file" "$plugins_dir/"
done

helpers_dir=
for candidate in \
  /usr/libexec/gstreamer-1.0 \
  /usr/lib/x86_64-linux-gnu/gstreamer1.0/gstreamer-1.0; do
  if [[ -d $candidate ]]; then
    helpers_dir=$candidate
    break
  fi
done
if [[ -z $helpers_dir ]]; then
  echo 'stage-gst-plugins: GStreamer helpers directory not found (looked in /usr/libexec/gstreamer-1.0, /usr/lib/x86_64-linux-gnu/gstreamer1.0/gstreamer-1.0)' >&2
  exit 1
fi

printf 'GSTREAMER_PLUGINS_DIR=%s\n' "$plugins_dir"
printf 'GSTREAMER_HELPERS_DIR=%s\n' "$helpers_dir"
