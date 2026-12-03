(() => {
  const failed = new Set();
  function update() {
    const diagnostics = document.getElementById("wikit-resource-diagnostics");
    if (!diagnostics) return;
    const list = diagnostics.querySelector("ul");
    for (const name of failed) {
      const row = document.createElement("li");
      row.textContent = `${name} · 加载失败`;
      list.append(row);
    }
    failed.clear();
    if (list.children.length) {
      diagnostics.hidden = false;
      diagnostics.querySelector("summary").textContent = "预览资源错误";
      diagnostics.querySelector("p").textContent = "基础释义仍可查看。请检查资源路径和文件名大小写。";
    }
  }
  document.addEventListener("error", event => {
    const resource = event.target;
    if (!(resource instanceof Element) || !resource.matches("img,link,script,source,audio,video")) return;
    const address = resource.currentSrc || resource.src || resource.href;
    if (!address || address.startsWith("data:")) return;
    let name;
    try {
      const path = new URL(address, document.baseURI).pathname;
      name = decodeURIComponent(path.slice(path.lastIndexOf("/") + 1));
    } catch (_) { return; }
    const list = document.querySelector("#wikit-resource-diagnostics ul");
    if (!name || failed.size + (list ? list.children.length : 0) >= 30) return;
    if (!list || !Array.from(list.children).some(row => row.textContent === `${name} · 加载失败`)) {
      failed.add(name);
      update();
    }
  }, true);
  document.addEventListener("DOMContentLoaded", update);
})();
