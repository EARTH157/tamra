import type { AppLanguage, ErrorCode, ErrorPayload, ResolvedLang } from "./types";

export function resolveLanguage(pref: AppLanguage): ResolvedLang {
  if (pref === "th" || pref === "en") return pref;
  if (typeof navigator !== "undefined" && navigator.language.toLowerCase().startsWith("th")) {
    return "th";
  }
  return "en";
}

export interface Strings {
  appName: string;
  tagline: string;
  // Onboarding
  welcomeTitle: string;
  welcomeSubtitle: string;
  dropTitle: string;
  dropHint: string;
  chooseFiles: string;
  trySample: string;
  sampleLoading: string;
  privateTitle: string;
  privateDesc: string;
  cloudTitle: string;
  cloudDesc: string;
  recommended: string;
  smartSetupNote: string;
  continueBtn: string;
  openWorkbench: string;
  // Sidebar
  workspace: string;
  newWorkspace: string;
  documents: string;
  addFiles: string;
  reindex: string;
  managedBadge: string;
  linkedReadOnly: string;
  threads: string;
  newChat: string;
  searchChats: string;
  highlights: string;
  noDocuments: string;
  noThreads: string;
  noHighlights: string;
  trustOffline: string;
  trustCloud: string;
  allFilesChecked: string;
  filesSelected: (n: number, total: number) => string;
  // Center modes
  modeSynthesis: string;
  modeCompare: string;
  modeDraft: string;
  modeMap: string;
  verifiedAgainst: (n: number) => string;
  thinkingLabel: string;
  staleBanner: (count: number) => string;
  recheckNow: string;
  askPlaceholder: string;
  send: string;
  answerMode: string;
  searchOnlyMode: string;
  deepReasoning: string;
  verifySelection: string;
  saveHighlight: string;
  exportAnswer: string;
  emptySynthesisTitle: string;
  emptySynthesisHint: string;
  // Compare & Check Draft
  compareTitle: string;
  compareTopicPlaceholder: string;
  runCompare: string;
  noContradictions: string;
  severity: string;
  draftTitle: string;
  draftPlaceholder: string;
  checkDraftBtn: string;
  numberMismatchLabel: string;
  // Verdicts
  verdictSupported: string;
  verdictPartial: string;
  verdictContradicted: string;
  verdictNotInSources: string;
  verdictExact: string;
  verdictStrong: string;
  verdictWeak: string;
  verdictNone: string;
  // Inspector
  inspectorTitle: string;
  inspectorEmpty: string;
  findInDoc: string;
  exportWithCitations: string;
  sourceQuote: string;
  openFilePreview: string;
  matchBadge: string;
  truncatedPreview: string;
  // New Workspace Modal
  wsModalTitle: string;
  wsNameLabel: string;
  wsNamePlaceholder: string;
  wsModeManaged: string;
  wsModeManagedDesc: string;
  wsModeLinked: string;
  wsModeLinkedDesc: string;
  wsFolderLabel: string;
  createBtn: string;
  cancelBtn: string;
  // Command Palette
  palettePlaceholder: string;
  paletteTitle: string;
  noPaletteResults: string;
  // Settings
  settingsTitle: string;
  tabAi: string;
  tabAppearance: string;
  tabIntegrations: string;
  aiModeLabel: string;
  providerLabel: string;
  modelLabel: string;
  apiKeyLabel: string;
  apiKeySaved: string;
  apiKeyMissing: string;
  saveKey: string;
  removeKey: string;
  themeLabel: string;
  themeLight: string;
  themeDark: string;
  themeWarm: string;
  languageLabel: string;
  langAuto: string;
  langThai: string;
  langEnglish: string;
  textSizeLabel: string;
  accentLabel: string;
  mcpLabel: string;
  mcpDesc: string;
  diagnosticsTitle: string;
  refreshDiagnostics: string;
  saveBtn: string;
  closeBtn: string;
  // Export
  exportTitle: string;
  formatLabel: string;
  paperLabel: string;
  orientationLabel: string;
  orgHeaderLabel: string;
  noteLabel: string;
  downloadBtn: string;
  // Misc
  dropOverlay: string;
  copied: string;
  exported: string;
  errorTitle: string;
  reloadBtn: string;
  showSidebar: string;
  showInspector: string;
  searchDocsShort: string;
}

const EN: Strings = {
  appName: "Tamra",
  tagline: "Precision Research Workbench",
  welcomeTitle: "Answers you can prove — directly from your documents",
  welcomeSubtitle:
    "Drop contracts, PDFs, spreadsheets, or try a bilingual legal sample pack. Every claim links straight to the exact paragraph and number.",
  dropTitle: "Drop files here to create your first workspace",
  dropHint: "Supports PDF, Word (.docx), Excel, CSV, PowerPoint, Markdown, TXT, and scanned images",
  chooseFiles: "Choose Files",
  trySample: "Try Sample Legal Pack (TH/EN)",
  sampleLoading: "Preparing sample documents...",
  privateTitle: "Private Offline (100% On-Device)",
  privateDesc: "Your documents never leave this computer. Smart Auto-Setup picks the best local model for your hardware.",
  cloudTitle: "Fast Cloud AI",
  cloudDesc: "Connect Anthropic, OpenAI, Google Gemini, OpenRouter, Ollama, or LM Studio with your own key stored in OS Keychain.",
  recommended: "Recommended",
  smartSetupNote: "Automatic hardware setup — no technical configuration required.",
  continueBtn: "Continue",
  openWorkbench: "Open Workbench",
  workspace: "Workspace",
  newWorkspace: "New Workspace",
  documents: "Document Library",
  addFiles: "Add Files",
  reindex: "Re-index",
  managedBadge: "Managed",
  linkedReadOnly: "Read-only",
  threads: "Research Threads",
  newChat: "New Chat",
  searchChats: "Search chats...",
  highlights: "Saved Highlights",
  noDocuments: "No documents yet. Drop files here or click Add Files.",
  noThreads: "No chats yet.",
  noHighlights: "Select any sentence in an answer to save a highlight.",
  trustOffline: "Private Offline · 0 bytes sent",
  trustCloud: "Cloud AI · Verified sources",
  allFilesChecked: "All files active",
  filesSelected: (n, total) => `${n}/${total} files active`,
  modeSynthesis: "Synthesis",
  modeCompare: "Compare",
  modeDraft: "Check Draft",
  modeMap: "Source Map",
  verifiedAgainst: (n) => `Verified against ${n} sources`,
  thinkingLabel: "Reasoning trace",
  staleBanner: (count) =>
    `${count} source file(s) changed since this answer was generated. Re-run to keep citations accurate.`,
  recheckNow: "Re-index",
  askPlaceholder: "Ask anything across your checked documents... (Enter to send, Shift+Enter for newline)",
  send: "Send",
  answerMode: "Answer",
  searchOnlyMode: "Search only",
  deepReasoning: "Deep reasoning",
  verifySelection: "Verify sentence",
  saveHighlight: "Highlight",
  exportAnswer: "Export",
  emptySynthesisTitle: "Ask a precise question",
  emptySynthesisHint:
    "Tamra checks every citation, normalizes Thai/Arabic digits, and lets you inspect the exact paragraph on the right.",
  compareTitle: "Compare & Contradiction Detection",
  compareTopicPlaceholder: "Focus topic (optional, e.g. termination notice, penalty rate)",
  runCompare: "Find Contradictions",
  noContradictions: "No contradictions detected across the selected sources.",
  severity: "Severity",
  draftTitle: "Check My Draft",
  draftPlaceholder: "Paste a memo, contract clause, or report paragraph to verify every claim and number against your documents...",
  checkDraftBtn: "Verify Draft",
  numberMismatchLabel: "Number mismatch",
  verdictSupported: "Supported",
  verdictPartial: "Partial",
  verdictContradicted: "Contradicted",
  verdictNotInSources: "Not in sources",
  verdictExact: "Exact quote",
  verdictStrong: "Strong match",
  verdictWeak: "Weak match",
  verdictNone: "Not found",
  inspectorTitle: "Live Source Inspector",
  inspectorEmpty: "Click any [n] citation pill or a document in the library to inspect it here.",
  findInDoc: "Find in document...",
  exportWithCitations: "Export with Citations",
  sourceQuote: "Cited Passage",
  openFilePreview: "Document Preview",
  matchBadge: "Match",
  truncatedPreview: "Preview truncated to keep scrolling fast.",
  wsModalTitle: "Create New Workspace",
  wsNameLabel: "Workspace Name",
  wsNamePlaceholder: "e.g. Commercial Lease Review",
  wsModeManaged: "Managed Vault",
  wsModeManagedDesc: "Drop single files directly into Tamra's private vault without touching your OS folders.",
  wsModeLinked: "Linked Folder (Read-only)",
  wsModeLinkedDesc: "Watch an existing folder safely. Tamra never modifies, moves, or deletes your files.",
  wsFolderLabel: "Folder Path",
  createBtn: "Create",
  cancelBtn: "Cancel",
  palettePlaceholder: "Jump to workspace, file, chat, or command...",
  paletteTitle: "Command Palette",
  noPaletteResults: "No matching items.",
  settingsTitle: "Settings",
  tabAi: "AI Setup",
  tabAppearance: "Appearance & Language",
  tabIntegrations: "Integrations & Diagnostics",
  aiModeLabel: "AI Mode",
  providerLabel: "Provider Preset",
  modelLabel: "Model",
  apiKeyLabel: "API Key (stored in OS Keychain)",
  apiKeySaved: "Configured",
  apiKeyMissing: "Not configured",
  saveKey: "Save Key",
  removeKey: "Remove",
  themeLabel: "Theme",
  themeLight: "Precision Studio (Light)",
  themeDark: "Precision Studio (Dark)",
  themeWarm: "Warm Paper",
  languageLabel: "Language",
  langAuto: "Auto (OS)",
  langThai: "ภาษาไทย",
  langEnglish: "English",
  textSizeLabel: "Text Size",
  accentLabel: "Accent",
  mcpLabel: "Enable local read-only MCP bridge",
  mcpDesc: "Allow external AI tools to search workspaces using a separate token.",
  diagnosticsTitle: "Privacy-safe Diagnostics",
  refreshDiagnostics: "Refresh",
  saveBtn: "Save",
  closeBtn: "Close",
  exportTitle: "Export with Citations",
  formatLabel: "Format",
  paperLabel: "Paper",
  orientationLabel: "Orientation",
  orgHeaderLabel: "Organization Header (optional)",
  noteLabel: "Subtitle / Internal Note (optional)",
  downloadBtn: "Export File",
  dropOverlay: "Drop files to add them to this Managed Workspace",
  copied: "Copied",
  exported: "Export complete",
  errorTitle: "Something went wrong",
  reloadBtn: "Reload Workbench",
  showSidebar: "Toggle sidebar",
  showInspector: "Toggle inspector",
  searchDocsShort: "Filter files...",
};

const TH: Strings = {
  appName: "Tamra",
  tagline: "โต๊ะทำงานค้นคว้าและตรวจหลักฐานแม่นยำ",
  welcomeTitle: "คำตอบที่พิสูจน์ได้จริง — อ้างอิงตรงจากเอกสารของคุณ",
  welcomeSubtitle:
    "วางไฟล์สัญญา รายงาน PDF ตาราง Excel หรือทดลองชุดกฎหมายตัวอย่างไทย–อังกฤษ ทุกประโยคอ้างอิงกลับไปยังย่อหน้าและตัวเลขต้นฉบับได้ทันที",
  dropTitle: "ลากและวางไฟล์ที่นี่เพื่อสร้างพื้นที่ทำงานแรก",
  dropHint: "รองรับ PDF, Word (.docx), Excel, CSV, PowerPoint, Markdown, TXT และรูปสแกน",
  chooseFiles: "เลือกไฟล์",
  trySample: "ทดลองชุดกฎหมายตัวอย่าง (TH/EN)",
  sampleLoading: "กำลังเตรียมเอกสารตัวอย่าง...",
  privateTitle: "ส่วนตัว 100% บนเครื่อง (ออฟไลน์)",
  privateDesc: "เอกสารไม่ออกจากเครื่องเลย ระบบจัดเตรียมโมเดลที่เหมาะกับเครื่องให้อัตโนมัติ ไม่ต้องตั้งค่าเทคนิค",
  cloudTitle: "Cloud AI ความเร็วสูง",
  cloudDesc: "เชื่อมต่อ Anthropic, OpenAI, Google Gemini, OpenRouter, Ollama หรือ LM Studio โดยเก็บคีย์อย่างปลอดภัยในระบบปฏิบัติการ",
  recommended: "แนะนำ",
  smartSetupNote: "ตั้งค่าฮาร์ดแวร์อัตโนมัติ — ใช้งานได้ทันทีโดยไม่ต้องรู้ศัพท์เทคนิค",
  continueBtn: "ดำเนินการต่อ",
  openWorkbench: "เข้าสู่โต๊ะทำงาน",
  workspace: "พื้นที่ทำงาน",
  newWorkspace: "สร้างใหม่",
  documents: "คลังเอกสาร",
  addFiles: "เพิ่มไฟล์",
  reindex: "จัดดัชนีใหม่",
  managedBadge: "Vault",
  linkedReadOnly: "อ่านอย่างเดียว",
  threads: "แชตค้นคว้า",
  newChat: "แชตใหม่",
  searchChats: "ค้นหาแชต...",
  highlights: "ข้อความที่ไฮไลต์",
  noDocuments: "ยังไม่มีเอกสาร ลากไฟล์มาวางหรือกด เพิ่มไฟล์",
  noThreads: "ยังไม่มีแชต",
  noHighlights: "เลือกข้อความในคำตอบเพื่อบันทึกไฮไลต์",
  trustOffline: "ออฟไลน์ส่วนตัว · ไม่ส่งข้อมูล",
  trustCloud: "Cloud AI · ตรวจอ้างอิงแล้ว",
  allFilesChecked: "ใช้งานครบทุกไฟล์",
  filesSelected: (n, total) => `เลือก ${n}/${total} ไฟล์`,
  modeSynthesis: "สังเคราะห์คำตอบ",
  modeCompare: "เปรียบเทียบ",
  modeDraft: "ตรวจร่างข้อความ",
  modeMap: "แผนที่แหล่งข้อมูล",
  verifiedAgainst: (n) => `ตรวจสอบกับ ${n} แหล่งอ้างอิง`,
  thinkingLabel: "ลำดับการคิด",
  staleBanner: (count) =>
    `เอกสารต้นฉบับ ${count} ไฟล์มีการเปลี่ยนแปลงหลังสร้างคำตอบนี้ กรุณาจัดดัชนีหรือถามใหม่เพื่อความถูกต้อง`,
  recheckNow: "จัดดัชนีใหม่",
  askPlaceholder: "ถามคำถามจากเอกสารที่เลือก... (Enter ส่ง, Shift+Enter ขึ้นบรรทัดใหม่)",
  send: "ส่ง",
  answerMode: "ตอบคำถาม",
  searchOnlyMode: "ค้นหาอย่างเดียว",
  deepReasoning: "คิดเชิงลึก",
  verifySelection: "ตรวจข้อความ",
  saveHighlight: "ไฮไลต์",
  exportAnswer: "ส่งออก",
  emptySynthesisTitle: "เริ่มถามคำถามอย่างแม่นยำ",
  emptySynthesisHint:
    "Tamra ตรวจการอ้างอิงทุกข้อ เทียบตัวเลขไทย–อารบิกอัตโนมัติ และเปิดดูย่อหน้าต้นฉบับด้านขวาได้ทันที",
  compareTitle: "เปรียบเทียบและตรวจข้อขัดแย้ง",
  compareTopicPlaceholder: "ระบุหัวข้อที่ต้องการเทียบ (ไม่บังคับ เช่น บอกเลิกสัญญา ค่าปรับ)",
  runCompare: "ตรวจหาข้อขัดแย้ง",
  noContradictions: "ไม่พบข้อขัดแย้งในเอกสารที่เลือก",
  severity: "ระดับ",
  draftTitle: "ตรวจร่างข้อความ (Check My Draft)",
  draftPlaceholder: "วางบันทึกร่าง ข้อสัญญา หรือย่อหน้ารายงาน เพื่อตรวจทุกข้อกล่าวอ้างและตัวเลขเทียบกับต้นฉบับ...",
  checkDraftBtn: "ตรวจสอบร่าง",
  numberMismatchLabel: "ตัวเลขไม่ตรง",
  verdictSupported: "สอดคล้อง",
  verdictPartial: "สอดคล้องบางส่วน",
  verdictContradicted: "ขัดแย้งกับต้นฉบับ",
  verdictNotInSources: "ไม่พบในเอกสาร",
  verdictExact: "ตรงทุกคำ",
  verdictStrong: "ใกล้เคียงมาก",
  verdictWeak: "หลักฐานอ่อน",
  verdictNone: "ไม่พบ",
  inspectorTitle: "ตัวตรวจแหล่งอ้างอิงสด",
  inspectorEmpty: "คลิกปุ่มอ้างอิง [n] หรือเลือกไฟล์ในคลังเอกสารเพื่อตรวจสอบที่นี่",
  findInDoc: "ค้นหาในเอกสาร...",
  exportWithCitations: "ส่งออกพร้อมอ้างอิง",
  sourceQuote: "ข้อความอ้างอิง",
  openFilePreview: "ตัวอย่างเอกสาร",
  matchBadge: "ความตรงกัน",
  truncatedPreview: "แสดงเนื้อหาบางส่วนเพื่อความลื่นไหล",
  wsModalTitle: "สร้างพื้นที่ทำงานใหม่",
  wsNameLabel: "ชื่อพื้นที่ทำงาน",
  wsNamePlaceholder: "เช่น ตรวจสัญญาเช่าอาคาร",
  wsModeManaged: "คลังจัดการโดย Tamra (Managed Vault)",
  wsModeManagedDesc: "ลากไฟล์เดี่ยวมาวางได้ทันทีโดยไม่ยุ่งกับโฟลเดอร์จริงของคุณ",
  wsModeLinked: "เชื่อมโฟลเดอร์ (อ่านอย่างเดียว)",
  wsModeLinkedDesc: "เฝ้าดูโฟลเดอร์เดิมอย่างปลอดภัย Tamra จะไม่แก้ไขหรือลบไฟล์ของคุณ",
  wsFolderLabel: "ที่อยู่โฟลเดอร์",
  createBtn: "สร้าง",
  cancelBtn: "ยกเลิก",
  palettePlaceholder: "ไปยังพื้นที่ทำงาน ไฟล์ แชต หรือคำสั่ง...",
  paletteTitle: "คำสั่งด่วน",
  noPaletteResults: "ไม่พบรายการที่ตรงกัน",
  settingsTitle: "ตั้งค่า",
  tabAi: "การตั้งค่า AI",
  tabAppearance: "หน้าตาและภาษา",
  tabIntegrations: "การเชื่อมต่อและข้อมูลระบบ",
  aiModeLabel: "โหมด AI",
  providerLabel: "ผู้ให้บริการ",
  modelLabel: "โมเดล",
  apiKeyLabel: "API Key (เก็บใน Keychain ของระบบ)",
  apiKeySaved: "ตั้งค่าแล้ว",
  apiKeyMissing: "ยังไม่ได้ตั้งค่า",
  saveKey: "บันทึกคีย์",
  removeKey: "ลบคีย์",
  themeLabel: "ธีม",
  themeLight: "Precision Studio (สว่าง)",
  themeDark: "Precision Studio (มืด)",
  themeWarm: "Warm Paper (กระดาษถนอมสายตา)",
  languageLabel: "ภาษา",
  langAuto: "อัตโนมัติ (ตามระบบ)",
  langThai: "ภาษาไทย",
  langEnglish: "English",
  textSizeLabel: "ขนาดตัวอักษร",
  accentLabel: "สีเน้น",
  mcpLabel: "เปิดใช้สะพาน MCP แบบอ่านอย่างเดียว",
  mcpDesc: "อนุญาตให้เครื่องมือ AI ภายนอกค้นหาเอกสารผ่านโทเค็นแยกต่างหาก",
  diagnosticsTitle: "ข้อมูลตรวจสอบระบบ (ปลอดภัยต่อความเป็นส่วนตัว)",
  refreshDiagnostics: "รีเฟรช",
  saveBtn: "บันทึก",
  closeBtn: "ปิด",
  exportTitle: "ส่งออกพร้อมอ้างอิง",
  formatLabel: "รูปแบบไฟล์",
  paperLabel: "ขนาดกระดาษ",
  orientationLabel: "แนวกระดาษ",
  orgHeaderLabel: "หัวกระดาษ / ชื่อหน่วยงาน (ไม่บังคับ)",
  noteLabel: "หมายเหตุรอง (ไม่บังคับ)",
  downloadBtn: "ส่งออกไฟล์",
  dropOverlay: "วางไฟล์เพื่อเพิ่มลงในพื้นที่ทำงานนี้",
  copied: "คัดลอกแล้ว",
  exported: "ส่งออกสำเร็จ",
  errorTitle: "เกิดข้อผิดพลาดที่ไม่คาดคิด",
  reloadBtn: "โหลดหน้าใหม่",
  showSidebar: "เปิด/ปิดแถบซ้าย",
  showInspector: "เปิด/ปิดตัวตรวจต้นฉบับ",
  searchDocsShort: "กรองไฟล์...",
};

export function getStrings(lang: ResolvedLang): Strings {
  return lang === "th" ? TH : EN;
}

export const ERROR_MESSAGES: Record<ResolvedLang, Record<ErrorCode, string>> = {
  en: {
    WORKSPACE_NAME_TAKEN: "That workspace name is already in use.",
    WORKSPACE_NOT_FOUND: "Workspace or file not found.",
    BAD_WORKSPACE_NAME: "Please enter a valid workspace name.",
    FOLDER_MISSING: "The selected folder could not be found.",
    FOLDER_OVERLAP: "This folder overlaps with another linked workspace.",
    FOLDER_NOT_ALLOWED: "This system or data folder cannot be linked.",
    LINKED_FOLDER_READ_ONLY: "Linked folders are read-only. Create a Managed Workspace to drop files.",
    FILE_UNSUPPORTED: "This file type is not supported.",
    FILE_NAME_NOT_ALLOWED: "This file name is not allowed.",
    FILE_TOO_LARGE: "This file exceeds the maximum supported size.",
    FILE_ALREADY_EXISTS: "A file with that name already exists in this workspace.",
    MODEL_MISSING: "Local model is not ready yet. Finish Smart Setup or switch to Cloud AI.",
    API_KEY_MISSING: "API key is missing. Open Settings > AI Setup to add a key or switch to Search only.",
    STREAM_BUSY: "Another response is still streaming. Please wait a moment.",
    INVALID_SETTINGS: "Invalid settings value.",
    UNAUTHORIZED: "Local session token is invalid or missing.",
    INTERNAL: "An internal error occurred. Please check diagnostics.",
  },
  th: {
    WORKSPACE_NAME_TAKEN: "มีชื่อพื้นที่ทำงานนี้อยู่แล้ว",
    WORKSPACE_NOT_FOUND: "ไม่พบพื้นที่ทำงานหรือไฟล์ที่ร้องขอ",
    BAD_WORKSPACE_NAME: "กรุณาระบุชื่อพื้นที่ทำงานให้ถูกต้อง",
    FOLDER_MISSING: "ไม่พบโฟลเดอร์ที่เลือก",
    FOLDER_OVERLAP: "โฟลเดอร์นี้ซ้อนทับกับพื้นที่ทำงานอื่นที่เชื่อมไว้แล้ว",
    FOLDER_NOT_ALLOWED: "ไม่อนุญาตให้เชื่อมโฟลเดอร์ระบบหรือโฟลเดอร์ข้อมูลของแอป",
    LINKED_FOLDER_READ_ONLY: "โฟลเดอร์ที่เชื่อมเป็นแบบอ่านอย่างเดียว กรุณาสร้าง Managed Workspace เพื่อวางไฟล์",
    FILE_UNSUPPORTED: "ยังไม่รองรับประเภทไฟล์นี้",
    FILE_NAME_NOT_ALLOWED: "ชื่อไฟล์นี้ไม่สามารถใช้งานได้",
    FILE_TOO_LARGE: "ไฟล์มีขนาดเกินขีดจำกัดที่รองรับ",
    FILE_ALREADY_EXISTS: "มีไฟล์ชื่อนี้อยู่ในพื้นที่ทำงานแล้ว",
    MODEL_MISSING: "โมเดลบนเครื่องยังไม่พร้อม กรุณาติดตั้งให้เสร็จหรือสลับไปใช้ Cloud AI",
    API_KEY_MISSING: "ยังไม่ได้ใส่ API Key กรุณาไปที่ ตั้งค่า > การตั้งค่า AI หรือเลือกโหมดค้นหาอย่างเดียว",
    STREAM_BUSY: "กำลังสร้างคำตอบก่อนหน้าอยู่ กรุณารอสักครู่",
    INVALID_SETTINGS: "ค่าการตั้งค่าไม่ถูกต้อง",
    UNAUTHORIZED: "โทเค็นเชื่อมต่อภายในไม่ถูกต้อง",
    INTERNAL: "เกิดข้อผิดพลาดภายใน กรุณาตรวจสอบข้อมูลระบบ",
  },
};

export function formatError(err: unknown, lang: ResolvedLang): string {
  if (err && typeof err === "object" && "code" in err) {
    const code = (err as ErrorPayload).code;
    const msg = ERROR_MESSAGES[lang][code];
    if (msg) return msg;
  }
  return ERROR_MESSAGES[lang].INTERNAL;
}

export function formatLocation(loc: Record<string, unknown> | undefined, lang: ResolvedLang): string {
  if (!loc) return "";
  const kind = String(loc.kind ?? "");
  const th = lang === "th";
  if (kind === "pdf") {
    const s = Number(loc.page_start ?? 1);
    const e = Number(loc.page_end ?? s);
    const label = s === e ? (th ? `หน้า ${s}` : `p. ${s}`) : th ? `หน้า ${s}-${e}` : `pp. ${s}-${e}`;
    return loc.ocr ? `${label} · OCR` : label;
  }
  if (kind === "docx") {
    const s = Number(loc.paragraph_start ?? 0) + 1;
    const e = Number(loc.paragraph_end ?? s - 1) + 1;
    return s === e ? (th ? `ย่อหน้า ${s}` : `para. ${s}`) : th ? `ย่อหน้า ${s}-${e}` : `paras. ${s}-${e}`;
  }
  if (kind === "xlsx") {
    const sheet = String(loc.sheet ?? (th ? "ชีต" : "Sheet"));
    const s = Number(loc.row_start ?? 1);
    const e = Number(loc.row_end ?? s);
    return s === e
      ? `${sheet}, ${th ? "แถว" : "row"} ${s}`
      : `${sheet}, ${th ? "แถว" : "rows"} ${s}-${e}`;
  }
  if (kind === "pptx") {
    const s = Number(loc.slide_start ?? 1);
    const e = Number(loc.slide_end ?? s);
    return s === e ? (th ? `สไลด์ ${s}` : `slide ${s}`) : th ? `สไลด์ ${s}-${e}` : `slides ${s}-${e}`;
  }
  if (kind === "text") {
    const s = Number(loc.line_start ?? 1);
    const e = Number(loc.line_end ?? s);
    return s === e ? (th ? `บรรทัด ${s}` : `line ${s}`) : th ? `บรรทัด ${s}-${e}` : `lines ${s}-${e}`;
  }
  return "";
}
