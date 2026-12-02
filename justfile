name := 'cosmic-ext-applet-bettermon'
appid := 'io.github._3ig.Bettermon'

# Set rootdir for staged installs (packaging), prefix for the install root.
rootdir := ''
prefix := '/usr'

base-dir := absolute_path(clean(rootdir / prefix))
bin-dst := base-dir / 'bin' / name
desktop-dst := base-dir / 'share' / 'applications' / appid + '.desktop'
icon-dst := base-dir / 'share' / 'icons' / 'hicolor' / 'scalable' / 'apps' / appid + '.svg'

default: build-release

# Compile with the release profile
build-release *args:
    cargo build --release {{args}}

# Compile with the release profile using vendored/locked dependencies
build-vendored *args:
    cargo build --release --frozen --offline {{args}}

# Run the unit and fixture tests
test:
    cargo test --release

# Open the popup content in a normal window, cycling through tabs
gallery:
    BETTERMON_GALLERY=1 cargo run --release

# Regenerate the README screenshots (takes ~1.5 min so graphs have history)
screenshots:
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --release
    tmp=$(mktemp -d)
    BETTERMON_SHOTS="$tmp" ./target/release/{{name}}
    mkdir -p docs/screenshots
    for f in "$tmp"/*.rgba; do
        n=$(basename "$f"); size=$(echo "$n" | cut -d. -f2); n=${n%%.*}
        magick -size "$size" -depth 8 "rgba:$f" -shave 3x3 -alpha set -fuzz 4% -fill none \
            -draw "color 0,0 floodfill" -trim +repage -channel A -fx "a>0.05?1:0" +channel \
            -strip -define png:compression-level=9 "docs/screenshots/$n.png"
    done
    rm -rf "$tmp"

# Print one sample of everything Bettermon reads
dump:
    cargo run --release -- --dump

# Install system-wide (use rootdir=/path for packaging)
install:
    install -Dm0755 target/release/{{name}} {{bin-dst}}
    install -Dm0644 res/{{appid}}.desktop {{desktop-dst}}
    install -Dm0644 res/icon.svg {{icon-dst}}

# Remove a system-wide install
uninstall:
    rm -f {{bin-dst}} {{desktop-dst}} {{icon-dst}}
