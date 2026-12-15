# Maintainer: Leandro A. Rodrigues <SEU_EMAIL_AQUI>
pkgname=downtube
pkgver=1.3.0
pkgrel=1
pkgdesc="TUI para baixar vídeos, músicas e playlists do YouTube via yt-dlp"
arch=('x86_64')
url="https://github.com/Leandro-74/DownTube"
license=('MIT')
depends=('ffmpeg' 'quickjs-ng')
optdepends=('yt-dlp-ejs: evita a necessidade de baixar o solucionador de desafios JS em tempo de execucao')
makedepends=('git' 'cargo')
# makepkg's default LTO turns ring's C objects into GCC LTO bytecode that the
# Rust link step cannot resolve.
options=('!lto')
source=(
  "$pkgname-$pkgver.tar.gz::https://github.com/Leandro-74/DownTube/archive/refs/tags/v$pkgver.tar.gz"
  "bgutil-pot-linux-x86_64::https://github.com/jim60105/bgutil-ytdlp-pot-provider-rs/releases/download/v0.8.1/bgutil-pot-linux-x86_64"
)
sha256sums=('SKIP' 'SKIP')

package() {
  cd "$srcdir/DownTube-$pkgver"

  # Build the Rust binary from source (helpers are system packages on Arch:
  # ffmpeg, quickjs-ng -> /usr/bin/qjs, and bgutil-pot below).
  cargo build --release --locked --manifest-path rust/Cargo.toml
  install -Dm755 rust/target/release/downtube "$pkgdir/usr/bin/downtube"

  # Vendored PO Token plugin for yt-dlp (loaded via --plugin-dirs).
  install -d "$pkgdir/usr/share/downtube/yt-dlp-plugins"
  cp -r rust/plugins/yt-dlp-plugins/bgutil-ytdlp-pot-provider \
    "$pkgdir/usr/share/downtube/yt-dlp-plugins/"

  # PO Token provider binary, resolved from /usr/bin by the wrapper.
  install -Dm755 "$srcdir/bgutil-pot-linux-x86_64" "$pkgdir/usr/bin/bgutil-pot"

  if [ -f LICENSE ]; then
    install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
  fi
}
