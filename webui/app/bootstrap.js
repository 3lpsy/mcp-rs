try {
  const {default: start} = await import('./management.js');
  await start();
} catch {
  const message = document.getElementById('boot');
  if (message) message.textContent = 'Could not load management. Reload this page to try again.';
}
addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
