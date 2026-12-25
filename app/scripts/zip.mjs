// L'archive des échantillons Excel inventés (xtb-echantillons.mjs, linxea-echantillons.mjs).
import { crc32 } from 'node:zlib';

/** Un zip sans compression, aux dates fixes : le même script rend toujours les mêmes octets. */
export function zip(fichiers) {
  const corps = [], index = [];
  let position = 0;
  for (const [nom, texte] of fichiers) {
    const n = Buffer.from(nom), d = Buffer.from(texte);
    const commun = Buffer.alloc(26);
    commun.writeUInt16LE(20, 0);
    commun.writeUInt16LE(0x21, 8);
    commun.writeUInt32LE(crc32(d), 10);
    commun.writeUInt32LE(d.length, 14);
    commun.writeUInt32LE(d.length, 18);
    commun.writeUInt16LE(n.length, 22);
    const tete = Buffer.concat([Buffer.from('PK\x03\x04', 'latin1'), commun, n, d]);
    const fin = Buffer.alloc(14);
    fin.writeUInt32LE(position, 10);
    index.push(Buffer.concat([Buffer.from('PK\x01\x02\x14\x00', 'latin1'), commun, fin]), n);
    corps.push(tete);
    position += tete.length;
  }
  const table = Buffer.concat(index), bout = Buffer.alloc(22);
  bout.write('PK\x05\x06', 'latin1');
  bout.writeUInt16LE(fichiers.length, 8);
  bout.writeUInt16LE(fichiers.length, 10);
  bout.writeUInt32LE(table.length, 12);
  bout.writeUInt32LE(position, 16);
  return Buffer.concat([...corps, table, bout]);
}

/** Un texte à l'abri dans du XML. */
export const X = (t) => t.replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' })[c]);
