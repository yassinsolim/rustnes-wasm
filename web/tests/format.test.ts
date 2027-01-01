import { describe, expect, it } from "vitest";
import { hex, kib, spriteInfo, tileInfo } from "../src/format.ts";

describe("format", () => {
  it("pads hexadecimal numbers", () => {
    expect(hex(0x0a, 2)).toBe("0A");
    expect(hex(0xc000, 4)).toBe("C000");
  });

  it("locates tiles in both banks", () => {
    expect(tileInfo(0)).toBe("Bank 0, tile $00 at $0000");
    expect(tileInfo(511)).toBe("Bank 1, tile $FF at $1FF0");
  });

  it("shows sizes", () => expect(kib(40960)).toBe("40 KiB"));

  it("decodes sprite attributes", () => {
    expect(spriteInfo([99, 7, 0x00, 12])).toEqual({
      x: 12, y: 100, tile: 7, palette: 4, flip: "none", layer: "front", onScreen: true,
    });
    expect(spriteInfo([239, 0, 0xe3, 0])).toMatchObject({ palette: 7, flip: "XY", layer: "behind", onScreen: false });
  });
});
