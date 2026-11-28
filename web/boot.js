// Installed before Trunk starts WASM, including in unsupported browsers.
window.ecurlFailure = (message) => {
  const overlay = document.getElementById('loading');
  if (!overlay) return;
  overlay.hidden = false;
  document.getElementById('load-message').textContent = message;
  document.getElementById('load-hint').textContent = 'Try a current Safari, Chrome, or Edge browser with WebGPU enabled.';
  document.getElementById('retry').hidden = false;
};
window.ecurlReady = () => {
  document.getElementById('loading').hidden = true;
  document.getElementById('game').focus({ preventScroll: true });
};
window.ecurlCheckGpu = async () => {
  if (!window.isSecureContext) throw new Error('WebGPU needs HTTPS or localhost. Open this game using a secure connection.');
  if (!navigator.gpu) throw new Error('This browser does not have WebGPU available.');
  const adapter = await navigator.gpu.requestAdapter({ powerPreference: 'high-performance' });
  if (!adapter) throw new Error('No compatible WebGPU graphics adapter was found.');
  document.getElementById('load-message').textContent = 'Preparing the sheet…';
  return true;
};
window.ecurlDebugEnabled = () => new URLSearchParams(location.search).has('debug');
window.ecurlState = (state) => { window.__ecurlState = JSON.parse(state); };
document.addEventListener('DOMContentLoaded', () => {
  const canvas = document.getElementById('game');
  for (const type of ['touchstart', 'touchmove', 'touchend']) {
    canvas.addEventListener(type, (event) => {
      if (event.cancelable) event.preventDefault();
    }, { passive: false });
  }
});
window.addEventListener('error', (event) => {
  if (!String(event.message).includes('Using exceptions for control flow')) window.ecurlFailure(event.message || 'The game could not start. Please reload.');
});
window.addEventListener('unhandledrejection', (event) => {
  const message = String(event.reason?.message || event.reason || 'The game could not start.');
  if (!message.includes('Using exceptions for control flow')) window.ecurlFailure(message);
});
document.addEventListener('contextmenu', (event) => event.preventDefault());
