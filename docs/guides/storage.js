// Four weeks of final AAC audio at each platform's target bitrate.
// The input and the calculation stay in this document.
const schedule = document.getElementById("schedule");
const meetings = document.getElementById("meetings");
const duration = document.getElementById("minutes");
const estimate = document.getElementById("estimate");
const error = document.getElementById("schedule-error");
const number = new Intl.NumberFormat(document.documentElement.lang, { maximumFractionDigits: 2 });

function updateStorage() {
  const weekly = meetings.valueAsNumber * duration.valueAsNumber;
  const valid = meetings.validity.valid && duration.validity.valid && weekly <= 7 * 24 * 60;
  estimate.hidden = !valid;
  error.hidden = valid;
  if (!valid) return;
  const total = weekly * 4;
  const megabytes = kbps => number.format(total * 60 * kbps / 8 / 1000) + " MB";
  document.getElementById("total").textContent = number.format(total);
  document.getElementById("mac-size").textContent = megabytes(48);
  document.getElementById("windows-size").textContent = megabytes(96);
}

schedule.addEventListener("input", updateStorage);
window.addEventListener("pageshow", updateStorage);
schedule.disabled = false;
updateStorage();
