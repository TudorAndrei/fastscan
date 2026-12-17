// Minimal ZIP archives for backups: "stored" entries only (no compression),
// no ZIP64, no encryption. Page images are JPEG and do not compress, so a
// stored archive is about as small and needs no third-party code.
//
// The reader treats the archive as untrusted input: it checks every offset
// and size against the archive and against the limits, and reads entries
// lazily through Blob slices.

const LOCAL_HEADER = 0x04034b50;
const CENTRAL_HEADER = 0x02014b50;
const END_OF_CENTRAL_DIRECTORY = 0x06054b50;
const LOCAL_HEADER_SIZE = 30;
const CENTRAL_HEADER_SIZE = 46;
const END_SIZE = 22;
const MAX_COMMENT = 0xffff;
/** General purpose flag bit 11: names are UTF-8. */
const UTF8_FLAG = 0x0800;
const ENCRYPTED_FLAG = 0x0001;
const STORED = 0;
/** ZIP 2.0, the lowest version that ZIP tools expect. */
const VERSION = 20;
const MAX_ZIP32 = 0xffffffff;
const MAX_ENTRIES_ZIP32 = 0xffff;

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[n] = c >>> 0;
  }
  return table;
})();

export function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of bytes) crc = CRC_TABLE[(crc ^ byte) & 0xff]! ^ (crc >>> 8);
  return (crc ^ 0xffffffff) >>> 0;
}

/** MS-DOS time and date fields. */
function dosDateTime(date: Date): { time: number; date: number } {
  const year = Math.min(Math.max(date.getFullYear(), 1980), 2107);
  return {
    time: (date.getHours() << 11) | (date.getMinutes() << 5) | Math.floor(date.getSeconds() / 2),
    date: ((year - 1980) << 9) | ((date.getMonth() + 1) << 5) | date.getDate(),
  };
}

export interface ZipInput {
  path: string;
  data: Blob;
}

/** Builds a stored ZIP archive. Reads each entry once to compute its CRC-32. */
export async function writeZip(entries: ZipInput[], modified = new Date()): Promise<Blob> {
  if (entries.length > MAX_ENTRIES_ZIP32) throw new Error("too many files for one archive");
  const encoder = new TextEncoder();
  const stamp = dosDateTime(modified);
  const parts: BlobPart[] = [];
  const central: Uint8Array<ArrayBuffer>[] = [];
  let offset = 0;

  for (const entry of entries) {
    const name = encoder.encode(entry.path);
    const size = entry.data.size;
    const crc = crc32(new Uint8Array(await entry.data.arrayBuffer()));
    if (offset + LOCAL_HEADER_SIZE + name.length + size > MAX_ZIP32) {
      throw new Error("backup is larger than 4 GB");
    }

    const local = new Uint8Array(LOCAL_HEADER_SIZE + name.length);
    const lv = new DataView(local.buffer);
    lv.setUint32(0, LOCAL_HEADER, true);
    lv.setUint16(4, VERSION, true);
    lv.setUint16(6, UTF8_FLAG, true);
    lv.setUint16(8, STORED, true);
    lv.setUint16(10, stamp.time, true);
    lv.setUint16(12, stamp.date, true);
    lv.setUint32(14, crc, true);
    lv.setUint32(18, size, true);
    lv.setUint32(22, size, true);
    lv.setUint16(26, name.length, true);
    lv.setUint16(28, 0, true);
    local.set(name, LOCAL_HEADER_SIZE);

    const header = new Uint8Array(CENTRAL_HEADER_SIZE + name.length);
    const cv = new DataView(header.buffer);
    cv.setUint32(0, CENTRAL_HEADER, true);
    cv.setUint16(4, VERSION, true);
    cv.setUint16(6, VERSION, true);
    cv.setUint16(8, UTF8_FLAG, true);
    cv.setUint16(10, STORED, true);
    cv.setUint16(12, stamp.time, true);
    cv.setUint16(14, stamp.date, true);
    cv.setUint32(16, crc, true);
    cv.setUint32(20, size, true);
    cv.setUint32(24, size, true);
    cv.setUint16(28, name.length, true);
    // Extra field, comment, disk number, attributes: all zero.
    cv.setUint32(42, offset, true);
    header.set(name, CENTRAL_HEADER_SIZE);

    parts.push(local, entry.data);
    central.push(header);
    offset += local.length + size;
  }

  const centralSize = central.reduce((sum, header) => sum + header.length, 0);
  if (offset + centralSize + END_SIZE > MAX_ZIP32) throw new Error("backup is larger than 4 GB");
  const end = new Uint8Array(END_SIZE);
  const ev = new DataView(end.buffer);
  ev.setUint32(0, END_OF_CENTRAL_DIRECTORY, true);
  ev.setUint16(8, entries.length, true);
  ev.setUint16(10, entries.length, true);
  ev.setUint32(12, centralSize, true);
  ev.setUint32(16, offset, true);
  return new Blob([...parts, ...central, end], { type: "application/zip" });
}

export interface ZipLimits {
  maxEntries: number;
  /** Largest central directory, in bytes. */
  maxDirectoryBytes: number;
}

export interface ZipEntry {
  path: string;
  size: number;
  crc32: number;
  /** Offset of the local header. */
  offset: number;
}

export class ZipError extends Error {
  constructor(message: string) {
    super(`not a valid backup archive: ${message}`);
    this.name = "ZipError";
  }
}

async function bytesAt(archive: Blob, start: number, length: number): Promise<Uint8Array> {
  if (start < 0 || length < 0 || start + length > archive.size)
    throw new ZipError("truncated file");
  return new Uint8Array(await archive.slice(start, start + length).arrayBuffer());
}

/** Reads entries of a stored ZIP archive without loading their data. */
export class ZipReader {
  private constructor(
    private readonly archive: Blob,
    readonly entries: ReadonlyMap<string, ZipEntry>,
    private readonly dataEnd: number,
  ) {}

  static async open(archive: Blob, limits: ZipLimits): Promise<ZipReader> {
    if (archive.size < END_SIZE) throw new ZipError("file is too small");
    if (archive.size > MAX_ZIP32) throw new ZipError("file is larger than 4 GB");

    // The end record is in the last 22 bytes plus a comment of up to 64 KiB.
    const tailLength = Math.min(archive.size, END_SIZE + MAX_COMMENT);
    const tailStart = archive.size - tailLength;
    const tail = await bytesAt(archive, tailStart, tailLength);
    const tv = new DataView(tail.buffer, tail.byteOffset, tail.byteLength);
    let endAt = -1;
    for (let i = tail.length - END_SIZE; i >= 0; i--) {
      if (
        tv.getUint32(i, true) === END_OF_CENTRAL_DIRECTORY &&
        i + END_SIZE + tv.getUint16(i + 20, true) === tail.length
      ) {
        endAt = i;
        break;
      }
    }
    if (endAt < 0) throw new ZipError("no end of central directory");

    const disk = tv.getUint16(endAt + 4, true);
    const directoryDisk = tv.getUint16(endAt + 6, true);
    const entriesOnDisk = tv.getUint16(endAt + 8, true);
    const count = tv.getUint16(endAt + 10, true);
    const directorySize = tv.getUint32(endAt + 12, true);
    const directoryOffset = tv.getUint32(endAt + 16, true);
    if (disk !== 0 || directoryDisk !== 0 || entriesOnDisk !== count) {
      throw new ZipError("multi-part archives are not supported");
    }
    if (
      count === MAX_ENTRIES_ZIP32 ||
      directoryOffset === MAX_ZIP32 ||
      directorySize === MAX_ZIP32
    ) {
      throw new ZipError("ZIP64 archives are not supported");
    }
    if (count > limits.maxEntries) throw new ZipError(`more than ${limits.maxEntries} files`);
    if (directorySize > limits.maxDirectoryBytes)
      throw new ZipError("central directory is too large");
    if (directoryOffset + directorySize !== tailStart + endAt) {
      throw new ZipError("central directory is not where the end record says");
    }

    const directory = await bytesAt(archive, directoryOffset, directorySize);
    const dv = new DataView(directory.buffer, directory.byteOffset, directory.byteLength);
    const decoder = new TextDecoder("utf-8", { fatal: true });
    const entries = new Map<string, ZipEntry>();
    let at = 0;
    let totalSize = 0;
    for (let i = 0; i < count; i++) {
      if (
        at + CENTRAL_HEADER_SIZE > directory.length ||
        dv.getUint32(at, true) !== CENTRAL_HEADER
      ) {
        throw new ZipError("damaged central directory");
      }
      const flags = dv.getUint16(at + 8, true);
      const method = dv.getUint16(at + 10, true);
      const crc = dv.getUint32(at + 16, true);
      const compressed = dv.getUint32(at + 20, true);
      const size = dv.getUint32(at + 24, true);
      const nameLength = dv.getUint16(at + 28, true);
      const extraLength = dv.getUint16(at + 30, true);
      const commentLength = dv.getUint16(at + 32, true);
      const offset = dv.getUint32(at + 42, true);
      const nameStart = at + CENTRAL_HEADER_SIZE;
      if (nameStart + nameLength + extraLength + commentLength > directory.length) {
        throw new ZipError("damaged central directory");
      }
      if (flags & ENCRYPTED_FLAG) throw new ZipError("encrypted files are not supported");
      if (method !== STORED || compressed !== size)
        throw new ZipError("compressed files are not supported");
      let path: string;
      try {
        path = decoder.decode(directory.subarray(nameStart, nameStart + nameLength));
      } catch {
        throw new ZipError("a file name is not UTF-8");
      }
      if (entries.has(path)) throw new ZipError(`duplicate file ${path}`);
      if (offset + LOCAL_HEADER_SIZE + nameLength + size > directoryOffset) {
        throw new ZipError(`file ${path} is outside the archive data`);
      }
      // Stored entries cannot overlap without their sizes adding up to more than the data.
      totalSize += size;
      if (totalSize > directoryOffset) throw new ZipError("file sizes are larger than the archive");
      entries.set(path, { path, size, crc32: crc, offset });
      at = nameStart + nameLength + extraLength + commentLength;
    }
    return new ZipReader(archive, entries, directoryOffset);
  }

  /** The data of one entry, after a check of its local header. */
  async read(path: string): Promise<Blob> {
    const entry = this.entries.get(path);
    if (!entry) throw new ZipError(`missing file ${path}`);
    const header = await bytesAt(this.archive, entry.offset, LOCAL_HEADER_SIZE);
    const hv = new DataView(header.buffer, header.byteOffset, header.byteLength);
    if (hv.getUint32(0, true) !== LOCAL_HEADER || hv.getUint16(8, true) !== STORED) {
      throw new ZipError(`damaged local header of ${path}`);
    }
    const start =
      entry.offset + LOCAL_HEADER_SIZE + hv.getUint16(26, true) + hv.getUint16(28, true);
    if (start + entry.size > this.dataEnd)
      throw new ZipError(`file ${path} is outside the archive data`);
    return this.archive.slice(start, start + entry.size);
  }

  /** The bytes of one entry, with a CRC-32 check. */
  async readBytes(path: string): Promise<Uint8Array> {
    const bytes = new Uint8Array(await (await this.read(path)).arrayBuffer());
    if (crc32(bytes) !== this.entries.get(path)?.crc32)
      throw new ZipError(`checksum mismatch in ${path}`);
    return bytes;
  }
}
