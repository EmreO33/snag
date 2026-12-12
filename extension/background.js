// Download with Snag.
//
// The whole extension is one move: turn a web address into a snag:// link
// and open it. The operating system hands that to Snag, which comes forward
// with the address in its box. Nothing is sent anywhere else, nothing is
// stored, and the extension never reads the page itself.

const MENU_PAGE = "snag-page";
const MENU_LINK = "snag-link";

function snagLink(address) {
  return "snag://download?url=" + encodeURIComponent(address);
}

// Only web pages. A blob: or data: address (what a video element often
// plays) means nothing outside this tab, so the page's own address is used.
function isWeb(address) {
  return typeof address === "string" && /^https?:\/\//i.test(address);
}

function sendToSnag(address, tab) {
  if (!isWeb(address) || !tab || tab.id === undefined) {
    return;
  }
  // Opening the link in the same tab leaves the page where it is: the
  // browser asks once whether to open Snag, and the tab stays put.
  chrome.tabs.update(tab.id, { url: snagLink(address) });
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
