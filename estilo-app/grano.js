// El fundido con grano de Toma, en canvas. Uso: barras(canvas, [{x, y, w, h, color: '--out'}]), en píxeles CSS.
// `color` es una variable de estilo.css, siempre en hex. Con `liso: true` la barra va sin grano (avisos y --live).

// Grano: multiplica la opacidad entre 0,58 y 1. Una sola textura, siempre la misma, para que no hierva al redibujar.
const GRANO = (() => {
  const c = Object.assign(document.createElement('canvas'), { width: 256, height: 512 });
  const g = c.getContext('2d'), img = g.createImageData(256, 512);
  let n = 0x9e3779b9;
  for (let i = 3; i < img.data.length; i += 4) {
    n ^= n << 13; n ^= n >>> 17; n ^= n << 5;
    img.data[i] = 255 * (1 - 0.42 * ((n >>> 0) / 4294967295));
  }
  g.putImageData(img, 0, 0);
  document.documentElement.style.setProperty('--grano', `url(${c.toDataURL()})`);
  return c;
})();

// Cuánto se deshace un bloque, de arriba (0) abajo (1).
const fundido = t => 1 - 0.92 * t ** 0.7;

function barras(canvas, lista) {
  const dpr = devicePixelRatio || 1, g = canvas.getContext('2d'), css = getComputedStyle(canvas);
  const W = Math.round(canvas.clientWidth * dpr), H = Math.round(canvas.clientHeight * dpr);
  if (canvas.width !== W || canvas.height !== H) { canvas.width = W; canvas.height = H; }
  g.clearRect(0, 0, W, H);
  // los bordes, al píxel
  const caja = b => {
    const x = Math.round(b.x * dpr), y = Math.round(b.y * dpr);
    return [x, y, Math.max(1, Math.round((b.x + b.w) * dpr) - x), Math.round((b.y + b.h) * dpr) - y];
  };
  const hex = b => css.getPropertyValue(b.color || '--out').trim();
  for (const b of lista) if (!b.liso) {
    const [x, y, w, h] = caja(b), grad = g.createLinearGradient(0, y, 0, y + h), c = hex(b);
    for (let i = 0; i <= 6; i++) grad.addColorStop(i / 6, c + Math.round(fundido(i / 6) * 255).toString(16).padStart(2, '0'));
    g.fillStyle = grad;
    g.fillRect(x, y, w, h);
  }
  // el grano se ancla a la gráfica, no a cada barra; una mota = medio punto
  const p = g.createPattern(GRANO, 'repeat'), mota = Math.max(1, Math.round(dpr / 2));
  p.setTransform(new DOMMatrix().scale(mota));
  g.imageSmoothingEnabled = false;
  g.globalCompositeOperation = 'destination-in';
  g.fillStyle = p;
  g.fillRect(0, 0, W, H);
  g.globalCompositeOperation = 'source-over';
  for (const b of lista) if (b.liso) { g.fillStyle = hex(b); g.fillRect(...caja(b)); }
}
