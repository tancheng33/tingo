import { api } from "../api";
import { $, $$, errorMessage, esc, toast } from "../dom";
import { t } from "../i18n";
import { confirmBox } from "../manage";

export interface Voices {
  enabled: boolean;
  profiles: { id: string; name: string }[];
}

export async function panelVoices() {
  const panel = $("#sPanel");
  function draw(state: Voices) {
    if (!panel.isConnected) return;
    panel.innerHTML = `<h2>${t("声纹记忆", "Voice memory")}</h2>
      <p class="hint">${t("在会议里点「改名与声纹」，确认对方同意后勾选「记住声音」。声纹只保存在本机，独立于会议文件。首次保存后自动开启匹配。", "Choose Names & voices in a meeting and check Remember voice with the speaker’s consent. Voice profiles stay on this device, separate from meetings. Matching starts when you save your first voice.")}</p>
      <label class="clip-choice"><input type="checkbox" id="voiceSwitch" ${state.enabled ? "checked" : ""} ${state.profiles.length ? "" : "disabled"}>
        ${t("转写完成后建议说话人姓名，核对并保存后生效", "Suggest names after transcription. Review and save to apply them.")}</label>
      <p class="hint">${t("暂停匹配会保留声纹。忘记声音会删除本机声纹，已写入会议的名字保持不变。", "Pausing keeps your saved voices. Forgetting removes a voice profile without changing existing meeting names.")}</p>
      <div class="voice-list">${state.profiles.map((p,i) => `<div class="voice-item"><strong>${esc(p.name)}</strong>
        <button class="btn" data-forget="${i}">${t("忘记声音", "Forget voice")}</button></div>`).join("") ||
        `<div class="note-box">${t("尚未记住任何声音", "No saved voices yet")}</div>`}</div>`;
    const toggle = $<HTMLInputElement>("#voiceSwitch", panel);
    const forget = $$<HTMLButtonElement>("[data-forget]", panel);
    const update = async (path: string, opts: Parameters<typeof api>[1]) => {
      toggle.disabled = true;
      forget.forEach(button => button.disabled = true);
      try { draw(await api<Voices>(path, opts)); }
      catch (e) { draw(state); toast(errorMessage(e), true); }
    };
    toggle.onchange = () => update("/api/voices", {method:"PUT",json:{enabled:toggle.checked}});
    forget.forEach((button,i) => button.onclick = async () => {
      const p = state.profiles[i];
      if (await confirmBox(t("忘记这个声音？", "Forget this voice?"),
        esc(t(`将删除「${p.name}」的本机声纹。以后需要再次录入才能匹配。`, `The local voice profile for ${p.name} will be deleted. You’ll need to enroll it again to match it.`)),
        t("忘记声音", "Forget voice"))) {
        await update("/api/voices/" + encodeURIComponent(p.id), {method:"DELETE"});
      }
    });
  }
  draw(await api<Voices>("/api/voices"));
}
