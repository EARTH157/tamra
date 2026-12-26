cask "tamra" do
  version "2.0.0-alpha.1"
  sha256 :no_check

  url "https://github.com/EARTH157/tamra/releases/download/v#{version}/Tamra_#{version}_aarch64.dmg"
  name "Tamra"
  desc "Offline-first desktop research workbench with exact document citations"
  homepage "https://github.com/EARTH157/tamra"

  depends_on macos: ">= :sonoma"
  depends_on arch: :arm64

  app "Tamra.app"

  zap trash: [
    "~/Library/Application Support/dev.tamra.desktop",
    "~/Library/Caches/dev.tamra.desktop",
    "~/Library/Preferences/dev.tamra.desktop.plist",
  ]
end
