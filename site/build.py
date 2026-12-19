"""Build the static site in target/site from site/ and Focal's own assets (Python 3.11+)."""
from pathlib import Path
import shutil
import tomllib

site = Path(__file__).resolve().parent
repo = site.parent
out = repo / "target/site"
version = tomllib.loads((repo / "crates/focal/Cargo.toml").read_text())["package"]["version"]

if out.exists():
    shutil.rmtree(out)
shutil.copytree(site / "public", out)
(out / "index.html").write_text((site / "index.html").read_text().replace("{{version}}", version))

# The app's typefaces, unmodified as their license asks, and the README's pictures.
fonts = ["iAWriterQuattroS-Regular.ttf", "iAWriterDuoS-Bold.ttf", "iAWriterMonoS-Regular.ttf", "LICENSE.md"]
images = ["icon.png", "hero-light.png", "diagrams.png", "folder-mode.png", "video.webp"]
for folder, source, names in [("fonts", "assets/fonts", fonts), ("images", "docs/images", images)]:
    (out / folder).mkdir()
    for name in names:
        shutil.copyfile(repo / source / name, out / folder / name)
print(f"Built the site for Focal {version} in {out}")
