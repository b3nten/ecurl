export default function initializer() {
  return {
    onStart() { document.getElementById('load-message').textContent = 'Loading the playground…'; },
    onProgress({ current, total }) {
      if (total) document.getElementById('progress-fill').style.width = `${Math.max(8, current / total * 100)}%`;
    },
    onSuccess() { document.getElementById('progress-fill').style.width = '100%'; },
    onFailure(error) { window.ecurlFailure(String(error?.message || error)); },
  };
}
