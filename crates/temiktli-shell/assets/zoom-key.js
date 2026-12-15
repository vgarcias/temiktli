(e) => {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return null;
  // La tecla del 0 sin Mayús restablece aunque escriba otra cosa (en AZERTY, «à»). Con Mayús no:
  // en español escribe «=».
  if (e.code === 'Digit0' && !e.shiftKey) return 0;
  // Manda la tecla que se escribe; `code` solo si la tecla no da un carácter (muerta, sin nombre).
  if (e.key && e.key.length === 1) {
    if (e.key === '+' || (e.key === '=' && !e.shiftKey)) return 1;
    if (e.key === '-') return -1;
    if (e.key === '0') return 0;
    return null;
  }
  if (e.code === 'Equal' || e.code === 'NumpadAdd') return 1;
  if (e.code === 'Minus' || e.code === 'NumpadSubtract') return -1;
  if (e.code === 'Digit0' || e.code === 'Numpad0') return 0;
  return null;
}
