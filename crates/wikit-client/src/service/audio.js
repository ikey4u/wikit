// Reuse one player so repeated taps and different pronunciation links do not overlap.
(() => {
  const player = document.createElement("audio");
  player.preload = "none";
  let message;
  function failed() {
    if (!message) {
      message = document.createElement("p");
      message.setAttribute("role", "status");
      document.body.append(message);
    }
    message.textContent = "This pronunciation could not be played.";
  }
  player.addEventListener("error", failed);
  document.addEventListener("click", event => {
    const link = event.target.closest && event.target.closest("a[data-wikit-audio]");
    if (!link) return;
    event.preventDefault();
    if (message) message.textContent = "";
    player.pause();
    player.src = link.href;
    if (!player.isConnected) document.body.append(player);
    player.play().catch(error => { if (error.name !== "AbortError") failed(); });
  });
})();
