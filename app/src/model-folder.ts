/* 识别模型放在哪个文件夹：首页、新手引导、设置 → 存储 共用。C 盘满了的人在第一次下载前就能换。 */

import { api } from "./api";
import { $maybe, errorMessage, esc, ICON, toast } from "./dom";
import { t } from "./i18n";
import { confirmBox, fmtBytes } from "./manage";
import { refreshEnv } from "./sidebar";
import { isBusy, S } from "./state";

export interface OldModels {
  path: string;
  bytes: number;
}

export function modelFolder(): string {
  const env = S.env;
  if (!env?.models_dir_changeable || !env.models_dir) return "";
  const note = env.models_dir_missing
    ? `<small class="bad">${t("找不到这个文件夹。请接上磁盘，或换个位置。", "This folder is unavailable. Connect the disk or choose another location.")}</small>`
    : env.models_free_bytes != null
      ? `<small>${t(`所在磁盘还剩 ${fmtBytes(env.models_free_bytes)}`, `${fmtBytes(env.models_free_bytes)} free on this disk`)}</small>`
      : "";
  return `
    <div class="model-dir" id="modelDir">
      <span>${t("模型位置", "Model location")}</span>
      <code title="${esc(env.models_dir)}">${esc(env.models_dir)}</code>
      <button class="btn" id="mdChange">${ICON.folder} ${t("更改", "Change")}</button>
      ${env.models_dir_default ? "" : `<button class="btn ghost" id="mdReset">${t("恢复默认", "Use default")}</button>`}
      <small id="mdStatus" role="status" aria-live="polite" hidden></small>
      ${note}
    </div>`;
}

/** 换好位置后调 `onChange` 重画所在的界面 */
export function bindModelFolder(onChange: () => void): void {
  const box = $maybe("#modelDir");
  if (!box) return;
  const buttons = Array.from(box.querySelectorAll<HTMLButtonElement>("button"));
  const lock = (on: boolean) => buttons.forEach((b) => (b.disabled = on));
  const move = async (path: string) => {
    if (S.jobs.some(isBusy) || isBusy(S.job)) {
      toast(t("请等录音、转写或下载完成后再换位置", "Wait for recording, transcription and downloads to finish first"), true);
      return;
    }
    if (S.env?.model_cached) {
      const where = path ? esc(path) : t("默认位置", "the default location");
      const body = t(`已下载的模型会复制到 ${where}，核对无误后再切换，不用重新下载。期间请不要退出 Tingo。`, `Downloaded models are copied to ${where} and verified before switching, so nothing is downloaded again. Keep Tingo open until it finishes.`);
      if (!(await confirmBox(t("更换模型位置？", "Change the model location?"), body, t("开始", "Start"), false))) return;
    }
    const status = box.querySelector<HTMLElement>("#mdStatus")!;
    lock(true);
    status.hidden = false;
    status.textContent = t("正在检查…", "Checking…");
    const timer = window.setInterval(async () => {
      try {
        const p = await api<{ active: boolean; copied_bytes: number; total_bytes: number }>("/api/storage/progress");
        if (p.active && p.total_bytes) status.textContent = t(`正在复制并核对 ${fmtBytes(p.copied_bytes)} / ${fmtBytes(p.total_bytes)}`, `Copying and verifying ${fmtBytes(p.copied_bytes)} / ${fmtBytes(p.total_bytes)}`);
      } catch {
        /* 结果以换位置的请求为准 */
      }
    }, 700);
    try {
      const r = await api<{ models_dir: string; old_models: OldModels | null }>("/api/storage/models", { json: { path } });
      clearInterval(timer);
      await refreshEnv();
      toast(t("模型位置已更换", "Model location changed"));
      if (r.old_models && S.env?.model_cached) await offerCleanup(r.old_models);
      onChange();
    } catch (e) {
      toast(errorMessage(e), true);
      status.hidden = true;
    } finally {
      clearInterval(timer);
      lock(false);
    }
  };
  const change = $maybe<HTMLButtonElement>("#mdChange");
  if (change)
    change.onclick = async () => {
      lock(true);
      let picked: string | null = null;
      try {
        picked = (await api<{ path: string | null }>("/api/storage/choose", { json: {} })).path;
      } catch (e) {
        toast(errorMessage(e), true);
      } finally {
        lock(false);
      }
      if (picked) await move(picked);
    };
  const reset = $maybe<HTMLButtonElement>("#mdReset");
  if (reset) reset.onclick = () => void move("");
}

/** 问要不要删掉旧位置的模型；删了返回 true */
export async function offerCleanup(old: OldModels): Promise<boolean> {
  const ok = await confirmBox(
    t(`删除旧位置的模型，腾出 ${fmtBytes(old.bytes)}？`, `Delete the old copy and free ${fmtBytes(old.bytes)}?`),
    t(`会直接删除 ${esc(old.path)} 里的识别模型，不进回收站。新位置的模型不受影响。`, `The speech models in ${esc(old.path)} are deleted permanently. The copy in the new location isn't affected.`),
    t("删除旧模型", "Delete old models"),
  );
  if (!ok) return false;
  try {
    const r = await api<{ freed_bytes: number }>("/api/storage/models/old", { method: "DELETE" });
    toast(t(`已腾出 ${fmtBytes(r.freed_bytes)}`, `Freed ${fmtBytes(r.freed_bytes)}`));
    return true;
  } catch (e) {
    toast(errorMessage(e), true);
    return false;
  }
}
