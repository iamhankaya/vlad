import type { Command } from "commander";
import type { Kit } from "../kit.js";
import type { Opts } from "../ctx.js";
import { buildNotice, sendNotice, type SendDeps } from "../../approver/notice.js";
import { createStore } from "../../approver/store.js";
import { approverDir } from "../../mode/token.js";
import { assertNotWorker } from "../../mode/guard.js";

/** `vlad notify` (T20261205-01). Kanal ayarı monitor'deki gibi approver `channel.json`'undan okunur. Test enjeksiyonu yalnız `registerNotify(…, deps)` ile. */
export type NotifyCliDeps = Partial<SendDeps>;

export function registerNotify(program: Command, k: Kit, deps: NotifyCliDeps = {}): void {
  const { def, out } = k;
  def(program, "notify <mesaj>", "Telefona eylemsiz haber gönderir (approver'ın ntfy kanalı)", async (message: string, o: Opts) => {
    try { assertNotWorker(); } catch { throw new Error("çalışan oturumu telefon haberi gönderemez (vlad notify yalnız VLAD/ana oturum)"); } // onay konusuna yazar
    const notice = buildNotice({ message, title: o.title as string | undefined, priority: o.priority as string | undefined, tags: o.tag as string[] | undefined });
    await sendNotice(notice, { ...deps, channel: deps.channel ?? (() => createStore(approverDir()).readChannel()) });
    out(o, { sent: true }, "gönderildi");
  })
    .option("--title <başlık>", "bildirim başlığı (varsayılan: VLAD)")
    .option("--priority <1-5>", "ntfy önceliği (varsayılan: 3)")
    .option("--tag <ad>", "ntfy etiketi, tekrarlanabilir (en çok 5; varsayılan: robot)", (v: string, acc: string[] | undefined) => [...(acc ?? []), v]);
}
