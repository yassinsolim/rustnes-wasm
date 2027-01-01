import type { SpriteBytes } from "./core.ts";

export function hex(value: number, digits: number): string {
  return value.toString(16).toUpperCase().padStart(digits, "0");
}

/** Describes tile 0-511 of the two pattern tables. */
export function tileInfo(tile: number): string {
  return `Bank ${tile >> 8}, tile $${hex(tile & 0xff, 2)} at $${hex(tile * 16, 4)}`;
}

export function kib(bytes: number): string {
  return `${bytes / 1024} KiB`;
}

export interface SpriteInfo {
  x: number;
  /** First line of the sprite; the hardware stores one less. */
  y: number;
  tile: number;
  palette: number;
  flip: string;
  layer: string;
  onScreen: boolean;
}

export function spriteInfo([y, tile, attributes, x]: SpriteBytes): SpriteInfo {
  const flip = `${attributes & 0x40 ? "X" : ""}${attributes & 0x80 ? "Y" : ""}`;
  return {
    x,
    y: y + 1,
    tile,
    palette: 4 + (attributes & 3),
    flip: flip || "none",
    layer: attributes & 0x20 ? "behind" : "front",
    onScreen: y < 239,
  };
}
