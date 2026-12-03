// Reuse one player so repeated taps and different pronunciation links do not overlap.
(() => {
  const player = document.createElement("audio");
  player.preload = "none";
  let message;
  function failed() {
    if (!message) {
      message = document.createElement("p");
      message.setAttribute("role", "status");
      message.className = "wikit-pronunciation-error";
      document.body.prepend(message);
    }
    message.hidden = false;
    message.textContent = "发音无法播放。请在词库中检查配套的 MDD 或音频文件。";
  }
  player.addEventListener("error", failed);
  document.addEventListener("click", event => {
    const link = event.target.closest && event.target.closest("a[data-wikit-audio]");
    if (!link) return;
    event.preventDefault();
    if (message) message.hidden = true;
    player.pause();
    if (link.href.startsWith("data:audio/") && link.href.endsWith(";base64,")) {
      failed();
      return;
    }
    player.src = link.href;
    if (!player.isConnected) document.body.append(player);
    player.play().catch(error => { if (error.name !== "AbortError") failed(); });
  });
})();
