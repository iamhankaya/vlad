import { NtfyChannel, type Notice, type NoticePriority } from "./ntfy.js";
import type { ChannelConfig } from "./types.js";

/**
 * `vlad notify`: eylemsiz telefon haberi (T20261205-01). Girdi doğrulaması ve gönderim.
 * Sır kuralı: hata metinleri yalnız sabit dizeler (ve HTTP durum kodu); kanal ayarı, konu, sunucu adresi, dosya yolu ya da alt hata metni taşınmaz.
 */
export const NOTICE_LIMITS = { message: 1000, title: 120, tags: 5, timeoutMs: 10_000 } as const;
const TAG_RE = /^[a-z0-9_-]{1,32}$/;
const PRIORITY_RE = /^[1-5]$/;
/** CR, LF, NEL ve Unicode satır/paragraf ayracı (Zl/Zp). */
const LINE_BREAK = /[\r\n\x85\p{Zl}\p{Zp}]/u;
const ANY_BREAK = /\r\n|[\r\n\x85\p{Zl}\p{Zp}]/gu;
/** LF dışındaki kontrol (Cc) karakterleri, yön değiştirme/görünmez biçim (Cf; emoji birleştirici U+200D hariç) ve eşsiz vekiller. */
const JUNK = /(?![\n\u{200d}])[\p{Cc}\p{Cf}\p{Cs}]/gu;
const clean = (s: string): string => s.replace(/\t/g, " ").replace(JUNK, "");
const length = (s: string): number => [...s].length;
/** Ekranda hiçbir şey göstermeyen metin (boşluk, görmezden gelinebilir kod noktaları, boş Braille) boş sayılır. */
const blank = (s: string): boolean => !s.replace(/[\p{White_Space}\p{Default_Ignorable_Code_Point}\u{2800}]/gu, "");

/**
 * Approver'ın kendi başlıkları (`renderNotification`: "VLAD onay: …", `publishResult`: "VLAD sonuc: …") taklit edilemez.
 * Karşılaştırma NFKC + görünmezler atılmış + tek boşluk + küçük harf üzerinde; başka alfabeden benzer harfler kapsam dışı.
 */
const RESERVED_TITLE = /^vlad (onay|sonu[cç])/;
const reserved = (title: string): boolean => RESERVED_TITLE.test(
  title.normalize("NFKC").replace(/\p{Default_Ignorable_Code_Point}/gu, "").replace(/\p{White_Space}+/gu, " ").trim().toLowerCase(),
);

export interface NoticeInput { message: string; title?: string; priority?: string; tags?: readonly string[] }

export function buildNotice(i: NoticeInput): Notice {
  const message = clean(i.message.replace(ANY_BREAK, "\n")).trim();
  if (blank(message)) throw new Error("mesaj boş olamaz");
  if (length(message) > NOTICE_LIMITS.message) throw new Error(`mesaj en çok ${NOTICE_LIMITS.message} karakter`);
  if (i.title !== undefined && LINE_BREAK.test(i.title)) throw new Error("başlıkta satır sonu (CR/LF) olamaz");
  const title = i.title === undefined ? "VLAD" : clean(i.title).trim();
  if (blank(title)) throw new Error("başlık boş olamaz");
  if (length(title) > NOTICE_LIMITS.title) throw new Error(`başlık en çok ${NOTICE_LIMITS.title} karakter`);
  if (reserved(title)) throw new Error("ayrılmış başlık: 'VLAD onay' ve 'VLAD sonuç' ile başlayamaz");
  if (i.priority !== undefined &&!PRIORITY_RE.test(i.priority)) throw new Error("öncelik 1-5 arası tamsayı olmalı");
  const tags = i.tags ?? [];
  if (tags.length > NOTICE_LIMITS.tags) throw new Error(`en çok ${NOTICE_LIMITS.tags} etiket`);
  if (!tags.every((t) => TAG_RE.test(t))) throw new Error("etiket [a-z0-9_-], 1-32 karakter olmalı");
  return {
    title, message,
    ...(i.priority === undefined ? {} : { priority: Number(i.priority) as NoticePriority }),
    ...(tags.length ? { tags: [...tags] } : {}),
  };
}

export interface SendDeps { channel: () => ChannelConfig | null; fetch?: typeof fetch; timeoutMs?: number }

function loadChannel(read: SendDeps["channel"]): ChannelConfig {
  let cfg: ChannelConfig | null;
  try { cfg = read(); } catch (e) { // alt hata yol/içerik taşıyabilir: aktarılmaz
    if ((e as NodeJS.ErrnoException).code !== "ENOENT") throw new Error("bildirim kanalı okunamadı (ayar bozuk ya da izni güvensiz)");
    cfg = null;
  }
  if (!cfg) throw new Error("bildirim kanalı yapılandırılmamış");
  return cfg;
}

export async function sendNotice(n: Notice, d: SendDeps): Promise<void> {
  const channel = new NtfyChannel(loadChannel(d.channel), d.fetch); // kurucu hataları sabit metin
  try {
    await channel.publishNotice(n, { timeoutMs: d.timeoutMs ?? NOTICE_LIMITS.timeoutMs });
  } catch (e) {
    const { message, name } = e as Error;
    if (/^ntfy: yayin basarisiz \(HTTP \d{3}\)$/.test(message)) throw new Error(message);
    throw new Error(`ntfy: yayin basarisiz (${name === "TimeoutError" ? "zaman asimi" : "ag hatasi"})`);
  }
}
