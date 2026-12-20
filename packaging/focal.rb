# Template for Casks/focal.rb in chenzizhao/homebrew-tap.
# After each release, update `version` and `sha256` from build/release/Focal-<version>.zip.sha256.
cask "focal" do
  version "0.7.0-1"
  sha256 "REPLACE_WITH_THE_ZIP_SHA256"

  url "https://github.com/chenzizhao/focal/releases/download/v#{version}/Focal-#{version}.zip"
  name "Focal"
  desc "Focused Markdown editor with live rendering, opened from the terminal (slim fork)"
  homepage "https://github.com/chenzizhao/focal"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on arch: :arm64
  depends_on macos: ">= :sonoma"

  app "Focal.app"
  binary "#{appdir}/Focal.app/Contents/MacOS/focal"

  caveats <<~EOS
    Focal is ad-hoc signed (not notarized by Apple). On first install, run:
      xattr -dr com.apple.quarantine "#{appdir}/Focal.app"
  EOS

  zap trash: [
    "~/Library/Application Support/Focal",
    "~/Library/Caches/com.niklasheer.focal",
    "~/Library/HTTPStorages/com.niklasheer.focal",
    "~/Library/Preferences/com.niklasheer.focal.plist",
    "~/Library/WebKit/com.niklasheer.focal",
  ]
end
