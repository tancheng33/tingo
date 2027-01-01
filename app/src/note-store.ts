import { api, ApiError, meetingPath } from "./api";
import { errorMessage } from "./dom";
import { t } from "./i18n";

export const kinds = ["todo", "decision", "question"] as const;
export type Kind = (typeof kinds)[number];
export interface Note { ms: number; text: string; kind?: Kind }
interface Snapshot { notes: Note[]; revision: string }

// 只保留尚未落盘的改动。切走马上回来也能接着写，不将私人笔记另存到浏览器缓存。
const pending = new Map<string, NoteStore>();

function equal(a: Note[], b: Note[]): boolean {
  return a.length === b.length && a.every((n, i) =>
    n.ms === b[i].ms && n.text === b[i].text && n.kind === b[i].kind);
}

async function request(id: string, json?: object): Promise<Snapshot> {
  const controller = new AbortController();
  const timer = window.setTimeout(() => controller.abort(), 2500);
  try {
    const data = await api<Snapshot>(meetingPath(id, "/notes"), {
      method: json ? "PUT" : "GET", json, signal: controller.signal,
    });
    if (!Array.isArray(data.notes) || !data.revision) throw new TypeError(t("笔记读取失败", "Could not read notes"));
    return data;
  } finally {
    clearTimeout(timer);
  }
}

export class NoteStore {
  private constructor(readonly id: string, private job: string | undefined, private saved: Snapshot) {}
  private writing?: Promise<boolean>;
  private timer?: number;
  private latest?: Note[];
  error = "";
  conflict = false;
  onStatus?: () => void;

  static async open(id: string, job?: string): Promise<NoteStore> {
    const existing = pending.get(id);
    if (existing) {
      // 录音被系统结束后仍有未保存的笔记，等旧请求结束，再以会后编辑的身份重试。
      if (!job && existing.job) {
        await existing.writing;
        existing.job = undefined;
      }
      if (existing.job === job && existing.dirty) return existing;
    }
    const data = await request(id);
    return new NoteStore(id, job, data);
  }

  async reload(): Promise<void> {
    await this.writing;
    this.saved = await request(this.id);
    this.latest = undefined;
    this.error = "";
    this.conflict = false;
    if (pending.get(this.id) === this) pending.delete(this.id);
  }

  get notes(): Note[] { return this.latest ?? this.saved.notes; }
  get dirty(): boolean { return !!this.latest; }
  get revision(): string { return this.saved.revision; }

  // 每次传入一份新的快照，输入过程中只保存最后一份。提交、收起或离开时立即写。
  update(notes: Note[], immediate = false): void {
    if (equal(notes, this.notes)) {
      if (immediate && this.dirty) void this.flush();
      return;
    }
    this.latest = notes;
    this.error = "";
    pending.set(this.id, this);
    clearTimeout(this.timer);
    if (immediate) void this.flush();
    else this.timer = window.setTimeout(() => void this.flush(), 450);
    this.onStatus?.();
  }

  flush(): Promise<boolean> {
    clearTimeout(this.timer);
    if (!this.latest) return Promise.resolve(true);
    this.writing ??= this.write().finally(() => { this.writing = undefined; });
    return this.writing;
  }

  private async send(notes: Note[]): Promise<Snapshot> {
    // 响应丢失时重发同一份数据，服务端能认出已成功的写入。之后再用新版本号保存下一行。
    const payload = { job: this.job, revision: this.saved.revision, notes };
    for (let attempt = 0; ; attempt++) {
      try {
        return await request(this.id, payload);
      } catch (e) {
        if (attempt >= 2 || !(e instanceof TypeError || (e instanceof ApiError && e.status >= 500))) throw e;
        await new Promise(resolve => setTimeout(resolve, 200 * (attempt + 1)));
      }
    }
  }

  private async write(): Promise<boolean> {
    while (this.latest) {
      const notes = this.latest;
      try {
        this.saved = await this.send(notes);
        this.conflict = false;
        // 写入过程中输入了下一行，接着用新版本号写，旧响应不能覆盖新内容。
        if (this.latest === notes) {
          this.latest = undefined;
          if (pending.get(this.id) === this) pending.delete(this.id);
        }
        this.error = "";
      } catch (error) {
        const timeout = error instanceof DOMException && error.name === "AbortError";
        this.conflict = error instanceof ApiError && error.status === 409;
        this.error = timeout ? t("笔记保存超时，请重试", "Saving notes timed out. Please retry.") : errorMessage(error);
        this.onStatus?.();
        return false;
      }
    }
    this.onStatus?.();
    return true;
  }
}
