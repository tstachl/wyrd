// Minimal types for the vendored QR encoder
// (`./qrcode-generator.mjs`, MIT © Kazuhiko Arase, v2.0.4 —
// vendored so the desktop build needs no new npm dependency and
// stays reproducible offline; upstream: `qrcode-generator`).
// Only the display path's surface is typed: auto version, one
// payload, SVG output.

export type QRTypeNumber =
  | 0
  | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10
  | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20
  | 21 | 22 | 23 | 24 | 25 | 26 | 27 | 28 | 29 | 30
  | 31 | 32 | 33 | 34 | 35 | 36 | 37 | 38 | 39 | 40;

export type QRErrorCorrectionLevel = "L" | "M" | "Q" | "H";

export interface QRCode {
  addData(data: string): void;
  make(): void;
  getModuleCount(): number;
  isDark(row: number, col: number): boolean;
  createSvgTag(opts?: { cellSize?: number; margin?: number; scalable?: boolean }): string;
}

export declare function qrcode(
  typeNumber: QRTypeNumber,
  errorCorrectionLevel: QRErrorCorrectionLevel,
): QRCode;

export default qrcode;
