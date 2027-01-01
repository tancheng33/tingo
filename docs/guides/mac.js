// Keep every answer readable when JavaScript is unavailable.
const picker = document.querySelector(".picker");
const mac = document.getElementById("mac");
const task = document.getElementById("task");
const answers = document.querySelectorAll(".answers > p");

function showAnswer() {
  let id = task.value;
  if (mac.value === "other") id = "other";
  else if (id === "call" && mac.value !== "15") id = "import";
  else if (id === "local" && mac.value === "13") id = "transcript";
  for (const answer of answers) answer.hidden = answer.id !== id;
}

picker.addEventListener("change", showAnswer);
window.addEventListener("pageshow", showAnswer);
showAnswer();
picker.hidden = false;
