// 原型共用脚本：深色模式由 ?dark=1 切换（画廊给每个 iframe 换 src）；
// 图标用 data-ic 占位，加载后替换成同一套 24×24 线稿，避免各屏各画一份。
if (new URLSearchParams(location.search).get('dark')) {
  document.documentElement.dataset.theme = 'dark';
}

const ICONS = {
  home: '<path d="M4 11.2 12 5l8 6.2V19a1 1 0 0 1-1 1h-4.5v-5h-5v5H5a1 1 0 0 1-1-1z"/>',
  book: '<path d="M5 5.5A1.5 1.5 0 0 1 6.5 4H11v16H6.5A1.5 1.5 0 0 1 5 18.5z"/><path d="M19 5.5A1.5 1.5 0 0 0 17.5 4H13v16h4.5A1.5 1.5 0 0 0 19 18.5z"/>',
  gear: '<circle cx="12" cy="12" r="3.2"/><path d="M12 3.5l1.6 2.1 2.6-.6.6 2.6 2.1 1.6-1.2 2.4 1.2 2.4-2.1 1.6-.6 2.6-2.6-.6L12 20.5l-1.6-2.1-2.6.6-.6-2.6L5.1 14.8 6.3 12.4 5.1 10l2.1-1.6.6-2.6 2.6.6z"/>',
  smiley: '<circle cx="12" cy="12" r="8.2"/><path d="M9 14.2c.8 1 1.8 1.6 3 1.6s2.2-.6 3-1.6"/><circle cx="9.4" cy="10" r=".9" fill="currentColor" stroke="none"/><circle cx="14.6" cy="10" r=".9" fill="currentColor" stroke="none"/>',
  keyboard: '<rect x="3" y="6.5" width="18" height="11" rx="2"/><path d="M6.5 10h1M9.6 10h1M12.7 10h1M15.8 10h1M6.5 13.4h1M9.6 13.4h1M12.7 13.4h1M15.8 13.4h1M8 16.2h8" stroke-width="1.5"/>',
  mic: '<rect x="9.4" y="3.6" width="5.2" height="9" rx="2.6"/><path d="M6.6 11.4a5.4 5.4 0 0 0 10.8 0M12 16.8V20"/>',
  hash: '<path d="M9.4 4 7.6 20M16.4 4l-1.8 16M4.6 9h15M3.8 15h15"/>',
  clipboard: '<rect x="6.4" y="4.6" width="11.2" height="15" rx="2"/><path d="M9.6 4.6V3.4h4.8v1.2M9.4 10h5.2M9.4 13.4h5.2"/>',
  chevronDown: '<path d="M6.5 9.5 12 15l5.5-5.5"/>',
  chevronRight: '<path d="M9.5 6.5 15 12l-5.5 5.5"/>',
  chevronLeft: '<path d="M14.5 6.5 9 12l5.5 5.5"/>',
  globe: '<circle cx="12" cy="12" r="8.2"/><path d="M3.8 12h16.4M12 3.8c2.2 2.4 3.3 5.2 3.3 8.2S14.2 17.8 12 20.2C9.8 17.8 8.7 15 8.7 12S9.8 6.2 12 3.8z"/>',
  trash: '<path d="M5 7h14M9.5 7V5.4h5V7M7 7l.8 12.2h8.4L17 7M10.4 10.4v6M13.6 10.4v6"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  pencil: '<path d="M4.6 19.4l.9-3.8L15.7 5.4a1.4 1.4 0 0 1 2 0l1 1a1.4 1.4 0 0 1 0 2L8.4 18.5z"/>',
  tune: '<path d="M4 8h9M17 8h3M4 16h4M12 16h8"/><circle cx="14.5" cy="8" r="2.2"/><circle cx="10" cy="16" r="2.2"/>',
  resize: '<path d="M12 4v16M8 7.5 12 4l4 3.5M8 16.5 12 20l4-3.5"/>',
  translate: '<path d="M4.5 6.5h8M8.5 4.5v2M10.4 6.5c-.4 3-2 5.4-4.4 6.8M6 9.5c.7 1.8 2 3.2 3.8 4"/><path d="M12.6 19.5l3.6-8.4 3.6 8.4M14 16.8h4.4"/>',
  lock: '<rect x="6.4" y="10.4" width="11.2" height="9" rx="2"/><path d="M9 10.4V8a3 3 0 0 1 6 0v2.4"/>',
  backspace: '<path d="M9.4 6h9.2A1.4 1.4 0 0 1 20 7.4v9.2a1.4 1.4 0 0 1-1.4 1.4H9.4L4 12z"/><path d="M12.4 9.4l4.4 5.2M16.8 9.4l-4.4 5.2" stroke-width="1.5"/>',
  check: '<path d="M5.5 12.6 10 17l8.5-9.4"/>',
  search: '<circle cx="11" cy="11" r="6.2"/><path d="M15.6 15.6 20 20"/>',
  info: '<circle cx="12" cy="12" r="8.2"/><path d="M12 11v5.4M12 8.2v.8"/>',
  cloud: '<path d="M7.6 18h8.6a3.6 3.6 0 0 0 .4-7.2A5.2 5.2 0 0 0 7 9.6 4.2 4.2 0 0 0 7.6 18z"/>',
  brush: '<path d="M5.2 18.6c1.6.8 3.4.2 3.9-1.4.3-1-.2-1.8-1-2.2l6.6-6.6 2.1 2.1-6.6 6.6c.4.9.1 2-.9 2.5"/><path d="M15.4 7.2 16.8 5.8a1.6 1.6 0 0 1 2.2 0l-.8-.8a1.6 1.6 0 0 1 0 2.2l-1.4 1.4"/>',
  chart: '<path d="M4.5 19.5h15M7 16V9M12 16V5.5M17 16v-4.5"/>',
  pieces: '<rect x="4.4" y="4.4" width="6.4" height="6.4" rx="1"/><rect x="13.2" y="4.4" width="6.4" height="6.4" rx="1"/><rect x="4.4" y="13.2" width="6.4" height="6.4" rx="1"/><rect x="13.2" y="13.2" width="6.4" height="6.4" rx="1"/>',
  swap: '<path d="M4.6 8.4h13.2M14.6 5.2l3.2 3.2-3.2 3.2M19.4 15.6H6.2M9.4 12.4 6.2 15.6l3.2 3.2"/>',
  shift: '<path d="M12 4.6 5 11.6h4v7.8h6v-7.8h4z"/>',
};

function paintIcons() {
  document.querySelectorAll('[data-ic]').forEach((el) => {
    const name = el.dataset.ic;
    const path = ICONS[name];
    if (!path) return;
    el.innerHTML =
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" ' +
      'stroke-linecap="round" stroke-linejoin="round" style="width:1em;height:1em;display:block">' + path + '</svg>';
    el.style.display = 'inline-flex';
  });
}

if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', paintIcons);
else paintIcons();
