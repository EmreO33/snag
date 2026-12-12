// Download with Snag.
//
// The whole extension is one move: hand the address of the page (or link,
// or video) to Snag, which downloads it. It goes through native messaging,
// the browser's own channel to a desktop app: the browser starts Snag's
// helper, which passes the address to the Snag already running or starts
// one. Only this extension may use that channel; web pages cannot. Nothing
// is sent anywhere else, nothing is stored, and the page is never read.

const HOST = "io.github.emreo33.snag";
const MENU_PAGE = "snag-page";
const MENU_LINK = "snag-link";

// Only web pages. A blob: or data: address (what a video element often
// plays) means nothing outside this tab, so the page's own address is used.
function isWeb(address) {
  return typeof address === "string" && /^https?:\/\//i.test(address);
}

function flag(tab, text, title) {
  const where = tab && tab.id !== undefined ? { tabId: tab.id } : {};
  chrome.action.setBadgeBackgroundColor({ ...where, color: text === "!" ? "#c0392b" : "#2e7d32" });
  chrome.action.setBadgeText({ ...where, text });
  chrome.action.setTitle({ ...where, title });
  setTimeout(() => {
    chrome.action.setBadgeText({ ...where, text: "" });
    chrome.action.setTitle({ ...where, title: "Download with Snag" });
  }, 4000);
}

function sendToSnag(address, tab) {
  if (!isWeb(address)) {
    flag(tab, "!", "Snag can only download web addresses (http or https).");
    return;
  }
  chrome.runtime.sendNativeMessage(HOST, { url: address, download: true }, (reply) => {
    if (chrome.runtime.lastError || !reply || !reply.ok) {
      const lastError = chrome.runtime.lastError && chrome.runtime.lastError.message;
      const why =
        (reply && reply.error) ||
        "Snag did not answer (" + (lastError || "no reply") + "). Install Snag 1.8 or later and open it once, then try again.";
      flag(tab, "!", why);
      return;
    }
    flag(tab, "ok", "Sent to Snag.");
  });
}

function makeMenus() {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: MENU_PAGE,
      title: "Download with Snag",
      contexts: ["page", "video", "audio", "image", "frame"],
    });
    chrome.contextMenus.create({
      id: MENU_LINK,
      title: "Download link with Snag",
      contexts: ["link"],
    });
  });
}

chrome.runtime.onInstalled.addListener(makeMenus);
chrome.runtime.onStartup.addListener(makeMenus);

chrome.action.onClicked.addListener((tab) => {
  sendToSnag(tab.url, tab);
});

chrome.contextMenus.onClicked.addListener((info, tab) => {
  if (info.menuItemId === MENU_LINK) {
    sendToSnag(info.linkUrl, tab);
  } else if (isWeb(info.srcUrl) && info.mediaType !== "image") {
    // A video or audio element with a real address of its own.
    sendToSnag(info.srcUrl, tab);
  } else {
    sendToSnag(info.pageUrl || (tab && tab.url), tab);
  }
});
