// Generate a simple 32x32 application icon (ICO + PNG) without external deps.
import { writeFileSync, mkdirSync } from 'node:fs';
import { deflateSync } from 'node:zlib';

const size = 32;
const pixels = Buffer.alloc(size * size * 4);
for (let y = 0; y < size; y++) {
  for (let x = 0; x < size; x++) {
    const i = (y * size + x) * 4;
    const border = x < 2 || y < 2 || x >= size - 2 || y >= size - 2;
    const bar = y >= 13 && y <= 18 && x >= 6 && x <= 25;
    let r = 0;
    let g = 0;
    let b = 0;
    let a = 255;
    if (border) {
      r = 31;
      g = 31;
      b = 34;
    } else if (bar) {
      r = 232;
      g = 255;
      b = 90;
    }
    pixels[i] = b;
    pixels[i + 1] = g;
    pixels[i + 2] = r;
    pixels[i + 3] = a;
  }
}

// ICO with one 32x32 32-bit BMP image.
const andRow = Math.ceil(size / 32) * 4;
const xorSize = size * size * 4;
const andSize = andRow * size;
const dib = Buffer.alloc(40 + xorSize + andSize);
dib.writeUInt32LE(40, 0);
dib.writeInt32LE(size, 4);
dib.writeInt32LE(size * 2, 8);
dib.writeUInt16LE(1, 12);
dib.writeUInt16LE(32, 14);
dib.writeUInt32LE(0, 16);
dib.writeUInt32LE(xorSize + andSize, 20);
dib.writeInt32LE(size, 24);
dib.writeInt32LE(size, 28);

// BMP pixel rows are bottom-up.
for (let y = 0; y < size; y++) {
  const srcRow = (size - 1 - y) * size * 4;
  pixels.copy(dib, 40 + y * size * 4, srcRow, srcRow + size * 4);
}

const icon = Buffer.alloc(6 + 16 + dib.length);
icon.writeUInt16LE(0, 0);
icon.writeUInt16LE(1, 2);
icon.writeUInt16LE(1, 4);
icon[6] = size;
icon[7] = size;
icon[8] = 0;
icon[9] = 0;
icon.writeUInt16LE(1, 10);
icon.writeUInt16LE(32, 12);
icon.writeUInt32LE(dib.length, 14);
icon.writeUInt32LE(22, 18);
dib.copy(icon, 22);

mkdirSync('src-tauri/icons', { recursive: true });
writeFileSync('src-tauri/icons/icon.ico', icon);

// PNG (RGBA, top-down)
function crc32(buf) {
  let c = 0xffffffff;
  for (const byte of buf) {
    c ^= byte;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  }
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const t = Buffer.from(type, 'ascii');
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([t, data])), 0);
  return Buffer.concat([len, t, data, crc]);
}
const raw = Buffer.alloc((size * 4 + 1) * size);
const rgba = Buffer.alloc(size * size * 4);
for (let y = 0; y < size; y++) {
  for (let x = 0; x < size; x++) {
    const src = (y * size + x) * 4;
    const dst = src;
    rgba[dst] = pixels[src + 2];
    rgba[dst + 1] = pixels[src + 1];
    rgba[dst + 2] = pixels[src];
    rgba[dst + 3] = pixels[src + 3];
  }
}
for (let y = 0; y < size; y++) {
  raw[y * (size * 4 + 1)] = 0;
  rgba.copy(raw, y * (size * 4 + 1) + 1, y * size * 4, (y + 1) * size * 4);
}
const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(size, 0);
ihdr.writeUInt32BE(size, 4);
ihdr[8] = 8;
ihdr[9] = 6;
const png = Buffer.concat([
  Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
  chunk('IHDR', ihdr),
  chunk('IDAT', deflateSync(raw)),
  chunk('IEND', Buffer.alloc(0)),
]);
writeFileSync('src-tauri/icons/icon.png', png);
console.log('icons written');
