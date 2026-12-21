(e) => {
  // Las teclas F de los paneles y órdenes (las de Dreamweaver y Zahualli), iguales en todas las
  // vistas. Devuelve el mensaje para Rust, `false` si hay que tragarse la tecla sin mandar nada o
  // `null` si no es asunto suyo. Con Alt nada es tecla F (Alt+F4 cierra la ventana).
  if (!/^F\d+$/.test(e.key) || e.altKey) return null;
  const ctrl = e.ctrlKey || e.metaKey;
  const shift = e.shiftKey;
  const section = (name) => ({ type: 'ShowSection', section: name });
  // F5 nunca llega al navegador interno: recargaría la vista. Con Ctrl o Mayús también actualiza.
  if (e.key === 'F5' && !(ctrl && shift)) return { type: 'RefreshView' };
  if (!ctrl && !shift) {
    switch (e.key) {
      case 'F1': return { type: 'OpenMenuByKey', name: 'help' };
      case 'F4': return { type: 'TogglePanel' };
      case 'F8': return section('files');
      case 'F12': return { type: 'PreviewInBrowser' };
      // WebView2 propondría la navegación con cursor.
      case 'F7': return false;
    }
    return null;
  }
  if (ctrl && !shift) {
    switch (e.key) {
      case 'F2': return section('insert');
      case 'F3': return section('props');
      case 'F7': return section('dom');
    }
    return null;
  }
  if (shift && !ctrl) {
    switch (e.key) {
      case 'F11': return section('styles');
      case 'F9': return { type: 'OpenMenuByKey', name: 'snippets' };
      case 'F7': return false;
    }
  }
  return null;
}
