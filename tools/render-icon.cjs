// Run with Node and @resvg/resvg-js 2.6.2 after editing the source SVGs.
// The app builds from the checked-in PNG and ICO without Node.
const fs = require("node:fs");
const path = require("node:path");
const { Resvg } = require("@resvg/resvg-js");
const asset = (name) => path.join(__dirname, "..", "ui", name);
const large = fs.readFileSync(asset("icon.svg"), "utf8");
const small = fs.readFileSync(asset("icon-small.svg"), "utf8");
const sizes = [16, 20, 24, 28, 32, 40, 48, 64, 96, 128, 256];
const directory = Buffer.alloc(6 + 16 * sizes.length);
directory.writeUInt16LE(1, 2);
directory.writeUInt16LE(sizes.length, 4);
let offset = directory.length;
const images = sizes.map((size, i) => {
  const png = new Resvg(size <= 32 ? small : large, {
    fitTo: { mode: "width", value: size },
  }).render().asPng();
  const entry = 6 + i * 16;
  directory[entry] = directory[entry + 1] = size === 256 ? 0 : size;
  directory.writeUInt16LE(1, entry + 4);
  directory.writeUInt16LE(32, entry + 6);
  directory.writeUInt32LE(png.length, entry + 8);
  directory.writeUInt32LE(offset, entry + 12);
  offset += png.length;
  return png;
});
fs.writeFileSync(asset("icon.png"), images.at(-1));
fs.writeFileSync(asset("app.ico"), Buffer.concat([directory, ...images]));
