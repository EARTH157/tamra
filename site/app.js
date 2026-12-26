const COPY = {
  th: {
    navFeatures: "ฟีเจอร์",
    navInstall: "วิธีติดตั้ง",
    heroBadge: "Apache-2.0 · Rust + Tauri 2 · ~15–25 MB",
    heroTitle: "คำตอบที่พิสูจน์ได้จริง จากเอกสารของคุณเอง",
    heroSubtitle:
      "โต๊ะทำงานค้นคว้าแบบออฟไลน์สำหรับงานกฎหมาย การแพทย์ การเงิน และวิจัย ทุกคำตอบผูกตรงกับย่อหน้าและตัวเลขต้นฉบับ ตรวจสอบได้ในคลิกเดียว",
    downloadCta: "ดาวน์โหลด Tamra 2.0",
    tabDirect: "ตัวติดตั้ง",
    f1Title: "ส่วนตัว 100% บนเครื่อง",
    f1Desc: "ทำงานออฟไลน์เต็มรูปแบบ เอกสารไม่ออกจากเครื่อง หรือเลือกต่อ Cloud AI ด้วยคีย์ของคุณเองใน Keychain",
    f2Title: "ตรวจตัวเลขไทย–อารบิก & ข้อขัดแย้ง",
    f2Desc: "Check My Draft และ Compare ตรวจจับตัวเลขคลาดเคลื่อนและเงื่อนไขที่ขัดกันข้ามเอกสารโดยอัตโนมัติ",
    f3Title: "รองรับทุกไฟล์ทำงานจริง",
    f3Desc: "PDF, Word (.docx), Excel, CSV, PowerPoint, Markdown, TXT และภาพสแกน พร้อมส่งออก DOCX/PDF/Typst/MD",
    unsignedTitle: "คำแนะนำสำหรับรุ่น Preview (ยังไม่ได้เซ็นใบรับรอง)",
    winGuide: "หากขึ้นหน้าต่าง “Windows protected your PC” ให้กด More info → Run anyway และตรวจสอบค่า SHA-256 จากหน้า Release",
    macGuide: "ลาก Tamra ไปไว้ใน Applications แล้วคลิกขวา → Open ในครั้งแรก หรือรัน xattr -cr /Applications/Tamra.app",
    footerNote: "ออกแบบเพื่อความแม่นยำและความเป็นส่วนตัว",
  },
  en: {
    navFeatures: "Features",
    navInstall: "Install",
    heroBadge: "Apache-2.0 · Rust + Tauri 2 · ~15–25 MB",
    heroTitle: "Answers you can prove — straight from your documents",
    heroSubtitle:
      "Offline-first desktop research workbench for legal, medical, finance, and research teams. Every claim links to the exact paragraph and number.",
    downloadCta: "Download Tamra 2.0",
    tabDirect: "Installer",
    f1Title: "100% Private On-Device",
    f1Desc: "Work completely offline so documents never leave your computer, or connect Cloud AI with keys stored in your OS keychain.",
    f2Title: "Thai/Arabic Digit & Contradiction Guard",
    f2Desc: "Check My Draft and Compare automatically catch mismatched figures and conflicting clauses across files.",
    f3Title: "Built for Real Documents",
    f3Desc: "PDF, Word (.docx), Excel, CSV, PowerPoint, Markdown, TXT, and scans — with DOCX, PDF, Typst, and Markdown export.",
    unsignedTitle: "Installing Unsigned Preview Builds",
    winGuide: "If SmartScreen shows “Windows protected your PC”, click More info → Run anyway after verifying the SHA-256 checksum on GitHub Releases.",
    macGuide: "Drag Tamra to Applications, right-click → Open the first time, or run xattr -cr /Applications/Tamra.app.",
    footerNote: "Built for accuracy and privacy.",
  },
};

const COMMANDS = {
  direct: "https://github.com/EARTH157/tamra/releases",
  winget: "winget install Tamra.Tamra",
  brew: "brew install --cask earth157/tap/tamra",
};

function detectOs() {
  const ua = navigator.userAgent.toLowerCase();
  if (ua.includes("win")) return "Windows x64 (.exe NSIS)";
  if (ua.includes("mac")) return "macOS Apple Silicon (.dmg)";
  if (ua.includes("linux")) return "Ubuntu / Linux (.deb / .AppImage)";
  return "Windows · macOS · Linux";
}

let lang = navigator.language.toLowerCase().startsWith("th") ? "th" : "en";

function renderLang() {
  document.documentElement.lang = lang;
  const dict = COPY[lang];
  for (const el of document.querySelectorAll("[data-i18n]")) {
    const key = el.getAttribute("data-i18n");
    if (key && dict[key]) el.textContent = dict[key];
  }
  const toggle = document.getElementById("lang-toggle");
  if (toggle) toggle.textContent = lang === "th" ? "EN" : "TH";
  const osEl = document.getElementById("detected-os");
  if (osEl) osEl.textContent = `Detected: ${detectOs()}`;
}

document.getElementById("lang-toggle")?.addEventListener("click", () => {
  lang = lang === "th" ? "en" : "th";
  renderLang();
});

for (const btn of document.querySelectorAll(".pkg-tab")) {
  btn.addEventListener("click", () => {
    for (const b of document.querySelectorAll(".pkg-tab")) b.classList.remove("active");
    btn.classList.add("active");
    const pkg = btn.getAttribute("data-pkg") || "direct";
    const box = document.getElementById("pkg-cmd");
    if (box) box.textContent = COMMANDS[pkg] || COMMANDS.direct;
  });
}

renderLang();
