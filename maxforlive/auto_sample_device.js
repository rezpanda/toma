// Node for Max bridge: the device's buttons -> the auto-sample CLI.
//
// Messages from the patch:
//   folder <max path>   folder chosen with [opendialog fold]
//   generate            run auto-sample on that folder
//   reveal              show the generated .adg in Finder
//
// Messages to the patch (left outlet):
//   folder <text>       what to show under the folder button
//   status <text>       progress / result line
//   busy <0|1>

const maxApi = require("max-api");
const { spawn } = require("child_process");
const fs = require("fs");
const path = require("path");

const CONFIG = JSON.parse(fs.readFileSync(path.join(__dirname, "config.json"), "utf8"));

let folder = null;
let lastAdg = null;
let child = null;

const status = (text) => maxApi.outlet("status", text);

// opendialog gives "Macintosh HD:/Users/me/x" -> "/Users/me/x"
function toPosix(maxPath) {
  const m = /^([^/:]+):(\/.*)$/.exec(maxPath);
  if (!m) return maxPath;
  if (fs.existsSync(m[2])) return m[2];
  const onVolume = path.join("/Volumes", m[1], m[2]);
  return fs.existsSync(onVolume) ? onVolume : m[2];
}

maxApi.addHandler("folder", (...parts) => {
  folder = toPosix(parts.join(" "));
  const shown = folder.split("/").slice(-2).join("/");
  maxApi.outlet("folder", shown);
  status("Listo. Pulsa GENERAR.");
});

maxApi.addHandler("generate", () => {
  if (child) return status("Ya estoy en ello…");
  if (!folder) return status("Primero elige la carpeta con las pistas.");

  const args = ["-m", "auto_sample", folder, "--json"];
  status("Arrancando…");
  maxApi.outlet("busy", 1);
  child = spawn(CONFIG.python, args, {
    cwd: CONFIG.project,
    env: Object.assign({}, process.env, { PYTHONIOENCODING: "utf-8", PYTHONUNBUFFERED: "1" }),
  });

  let buffer = "";
  let stderr = "";
  child.stdout.on("data", (chunk) => {
    buffer += chunk.toString();
    let nl;
    while ((nl = buffer.indexOf("\n")) >= 0) {
      const line = buffer.slice(0, nl).trim();
      buffer = buffer.slice(nl + 1);
      if (line) handle(line);
    }
  });
  child.stderr.on("data", (chunk) => { stderr += chunk.toString(); });
  child.on("error", (err) => {
    status("No puedo lanzar Python: " + err.message);
    child = null;
    maxApi.outlet("busy", 0);
  });
  child.on("close", (code) => {
    if (code !== 0 && stderr.trim()) {
      const lines = stderr.trim().split("\n");
      status("✘ " + lines[lines.length - 1]);
    }
    child = null;
    maxApi.outlet("busy", 0);
  });
});

function handle(line) {
  let ev;
  try { ev = JSON.parse(line); } catch (e) { return; }
  switch (ev.event) {
    case "result":
      lastAdg = ev.adg;
      status(`✔ ${ev.kit} listo. Arrástralo desde User Library › Presets › Instruments › Drum Rack.`);
      break;
    case "error":
      status("✘ " + ev.message);
      break;
    case "done":
      break;
    default:
      status(ev.message);
  }
}

maxApi.addHandler("reveal", () => {
  if (!lastAdg) return status("Todavía no has generado ningún kit.");
  spawn("open", ["-R", lastAdg]);
});

status("Elige la carpeta con las pistas (KICK IN.wav, ROOM.wav…).");
