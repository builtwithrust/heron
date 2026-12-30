// Heron — live SNMP UI. Devices, sensors, and walk results come from the Rust backend.

const state = {
  selectedDeviceId: null,
  selectedSensorIdx: 0,
  chartRange: 60,
  series: [],
  devices: [],
  traps: [],
  trapListener: { enabled: false, port: 1162, bound: false, error: null },
  mibTree: [
    { name: "SNMPv2-MIB::system", oid: "1.3.6.1.2.1.1" },
    { name: "IF-MIB::ifTable", oid: "1.3.6.1.2.1.2.2.1" },
    { name: "IF-MIB::ifXTable (64-bit)", oid: "1.3.6.1.2.1.31.1.1.1" },
    { name: "IP-MIB::ipAddressTable", oid: "1.3.6.1.2.1.4.34.1" },
    { name: "BRIDGE-MIB::dot1dTpFdbTable", oid: "1.3.6.1.2.1.17.4.3.1" },
    { name: "Q-BRIDGE-MIB::dot1qVlanStaticTable", oid: "1.3.6.1.2.1.17.7.1.4.3.1" },
    { name: "HOST-RESOURCES::hrSystem", oid: "1.3.6.1.2.1.25.1" },
    { name: "HOST-RESOURCES::hrProcessor", oid: "1.3.6.1.2.1.25.3.3.1" },
    { name: "HOST-RESOURCES::hrStorage", oid: "1.3.6.1.2.1.25.2.3.1" },
    { name: "HOST-RESOURCES::hrSWRun", oid: "1.3.6.1.2.1.25.4.1.1" },
    { name: "UCD-SNMP-MIB::laTable", oid: "1.3.6.1.4.1.2021.10.1" },
    { name: "ENTITY-SENSOR-MIB::entPhySensorTable", oid: "1.3.6.1.2.1.99.1.1.1" },
    { name: "LLDP-MIB::lldpRemTable", oid: "1.0.8802.1.1.2.1.4.1.1" },
    { name: "UPS-MIB::upsBattery", oid: "1.3.6.1.2.1.33.1.2" },
    { name: "UPS-MIB::upsInput", oid: "1.3.6.1.2.1.33.1.3" },
    { name: "UPS-MIB::upsOutput", oid: "1.3.6.1.2.1.33.1.4" },
    { name: "UPS-MIB::upsAlarm", oid: "1.3.6.1.2.1.33.1.6" },
    { name: "Printer-MIB::prtMarkerSuppliesTable", oid: "1.3.6.1.2.1.43.11.1.1" }
  ],
  mibWalkResults: [],
};

function toast(msg, kind = "info") {
  const stack = document.getElementById("toastStack");
  const el = document.createElement("div");
  el.className = `toast ${kind}`;
  el.textContent = msg;
  stack.appendChild(el);
  setTimeout(() => el.remove(), 3400);
}

// Navigation
document.querySelectorAll(".nav-item").forEach(btn => {
  btn.addEventListener("click", () => {
    document.querySelectorAll(".nav-item").forEach(b => b.classList.remove("active"));
    document.querySelectorAll(".view").forEach(v => v.classList.remove("active"));
    btn.classList.add("active");
    document.getElementById(`view-${btn.dataset.view}`).classList.add("active");
    if (btn.dataset.view === "dashboard") drawChart();
  });
});

// Alert subtabs
document.querySelectorAll(".subtab").forEach(btn => {
  btn.addEventListener("click", () => {
    document.querySelectorAll(".subtab").forEach(b => b.classList.remove("active"));
    document.querySelectorAll(".subtab-panel").forEach(p => p.classList.remove("active"));
    btn.classList.add("active");
    document.getElementById(`alert-tab-${btn.dataset.alertTab}`).classList.add("active");
  });
});

// Theme toggle
document.getElementById("toggleTheme").addEventListener("click", () => {
  const cur = document.documentElement.getAttribute("data-theme") === "light" ? "dark" : "light";
  document.documentElement.setAttribute("data-theme", cur);
  localStorage.setItem("heron.uiTheme", cur);
  drawChart();
});

// Modals
function openModal(id) { document.getElementById(id).classList.remove("hidden"); }
function closeModal(id) { document.getElementById(id).classList.add("hidden"); }
document.getElementById("openAddDevice").addEventListener("click", () => openModal("addDeviceModal"));
document.getElementById("openSettings").addEventListener("click", () => {
  document.getElementById("trapListenEnabled").checked = state.trapListener.enabled;
  document.getElementById("trapListenPort").value = state.trapListener.port || 1162;
  openModal("settingsModal");
});

// About, from the title bar
const aboutModal = document.getElementById("aboutModal");
document.getElementById("openAbout").addEventListener("click", () => {
  loadAbout();
  openModal("aboutModal");
});

let aboutLoaded = false;
async function loadAbout() {
  const tauri = window.__TAURI__;
  if (aboutLoaded || !tauri) return;
  try {
    const info = await tauri.core.invoke("app_info");
    document.getElementById("aboutVersion").textContent = info.version;
    const link = (id, text, url) => {
      const a = document.getElementById(id);
      a.textContent = text;
      a.dataset.url = url;
    };
    link("aboutAuthor", info.author, `mailto:${info.author}`);
    link("aboutRepository", info.repository, info.repository);
    aboutLoaded = true;
  } catch (_) {
    // Leave the placeholders; updates below still work.
  }
}

async function openExternalUrl(url) {
  if (!url) return;
  const tauri = window.__TAURI__;
  if (!tauri) {
    window.open(url, "_blank", "noopener");
    return;
  }
  try {
    await tauri.core.invoke("open_url", { url });
  } catch (err) {
    toast(`Could not open the link: ${err}`, "crit");
  }
}

aboutModal.addEventListener("click", (e) => {
  const link = e.target.closest(".about-link");
  if (link) {
    e.preventDefault();
    openExternalUrl(link.dataset.url);
    return;
  }
  if (e.target === aboutModal) closeModal("aboutModal");
});
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !aboutModal.classList.contains("hidden")) closeModal("aboutModal");
});
document.querySelectorAll("[data-close]").forEach(b => b.addEventListener("click", () => closeModal(b.dataset.close)));

document.getElementById("confirmAddDevice").addEventListener("click", () => {
  const tauri = window.__TAURI__;
  const address = document.getElementById("newDevAddr").value.trim();
  const displayName = document.getElementById("newDevName").value.trim() || address;
  const groupTag = document.getElementById("newDevGroup").value;
  const savedId = Number(document.getElementById("newDevCred").value);
  if (!address) {
    toast("Enter an IP address or hostname", "warn");
    return;
  }
  if (!tauri) {
    toast("Open heron.exe to save devices", "warn");
    return;
  }
  const credReq = credentialRequest(displayName, address);
  if ((!Number.isFinite(savedId) || savedId <= 0) && credReq.version === "v3" && !credReq.username) {
    toast("SNMPv3 needs a username", "warn");
    return;
  }
  const ready = Number.isFinite(savedId) && savedId > 0
    ? Promise.resolve(savedId)
    : tauri.core.invoke("add_credential", { req: credReq });
  ready
    .then((credentialProfileId) => tauri.core.invoke("add_device", {
      req: { displayName, address, groupTag, credentialProfileId }
    }))
    .then((id) => {
      closeModal("addDeviceModal");
      state.selectedDeviceId = id;
      document.getElementById("pollerText").textContent = "Poller: polling";
      return tauri.core.invoke("poll_device_now", { deviceId: id }).catch((err) => {
        toast(`SNMP poll failed: ${err}`, "crit");
      });
    })
    .then(() => refreshCredentials())
    .catch((err) => toast(`Save failed: ${err}`, "crit"));
});

document.getElementById("saveSettingsBtn").addEventListener("click", () => {
  const tauri = window.__TAURI__;
  const enabled = document.getElementById("trapListenEnabled").checked;
  const port = Number(document.getElementById("trapListenPort").value) || 1162;
  if (!tauri) {
    closeModal("settingsModal");
    return;
  }
  tauri.core.invoke("set_trap_listener", { enabled, port })
    .then(() => {
      closeModal("settingsModal");
      toast("Trap listener settings saved. Restart Heron to apply them.", "ok");
    })
    .catch((err) => toast(`Could not save trap listener settings: ${err}`, "crit"));
});

function syncCredentialVersionFields() {
  const usingSaved = document.getElementById("newDevCred").value !== "";
  const version = document.getElementById("credVersion").value;
  const isV3 = !usingSaved && version === "v3";
  const showNew = !usingSaved;
  document.getElementById("credVersion").closest("label").classList.toggle("hidden", !showNew);
  document.getElementById("credPort").closest("label").classList.toggle("hidden", !showNew);
  document.getElementById("credCommunityWrap").classList.toggle("hidden", !showNew || isV3);
  document.querySelectorAll(".v3-field").forEach((el) => el.classList.toggle("hidden", !isV3));
}

function credentialRequest(displayName, address) {
  const version = document.getElementById("credVersion").value;
  const community = document.getElementById("credCommunity").value.trim() || "public";
  const username = document.getElementById("credUser").value.trim();
  const label = version === "v3" ? username || "v3" : community;
  return {
    name: `${displayName || address} (${version} ${label})`,
    version,
    port: Number(document.getElementById("credPort").value) || 161,
    timeoutMs: 2000,
    retries: 1,
    community,
    username,
    securityLevel: document.getElementById("credSecLevel").value,
    authProto: document.getElementById("credAuthProto").value,
    authPass: document.getElementById("credAuthPass").value,
    privProto: document.getElementById("credPrivProto").value,
    privPass: document.getElementById("credPrivPass").value,
    contextName: document.getElementById("credContext").value.trim() || null
  };
}

function fillCredentialSelect(creds) {
  const sel = document.getElementById("newDevCred");
  if (!sel) return;
  const current = sel.value;
  const options = [`<option value="">Enter credentials below</option>`];
  if (Array.isArray(creds)) {
    creds.forEach((c) => {
      options.push(`<option value="${esc(c.id)}">${esc(c.name)} (${esc(String(c.version).toUpperCase())} :${esc(c.port)})</option>`);
    });
  }
  sel.innerHTML = options.join("");
  if (current && [...sel.options].some((o) => o.value === current)) sel.value = current;
  syncCredentialVersionFields();
}

function refreshCredentials() {
  const tauri = window.__TAURI__;
  if (!tauri) return Promise.resolve();
  return tauri.core.invoke("list_credentials").then((creds) => {
    fillCredentialSelect(creds);
  }).catch(() => {});
}

document.getElementById("credVersion").addEventListener("change", syncCredentialVersionFields);
document.getElementById("newDevCred").addEventListener("change", syncCredentialVersionFields);
document.getElementById("openAddDevice").addEventListener("click", () => refreshCredentials());
syncCredentialVersionFields();

// Filters & Layout
["deviceSearch", "groupFilter", "statusFilter", "layoutMode"].forEach(id => {
  document.getElementById(id).addEventListener("input", renderDevices);
  document.getElementById(id).addEventListener("change", renderDevices);
});

document.getElementById("chartRange").addEventListener("change", (e) => {
  state.chartRange = Number(e.target.value);
  loadSensorHistory();
});

document.getElementById("pollNowAll").addEventListener("click", () => {
  const tauri = window.__TAURI__;
  if (!tauri) return;
  const ids = state.devices.map((d) => d.id);
  if (!ids.length) {
    toast("No devices to poll", "warn");
    return;
  }
  document.getElementById("pollerText").textContent = "Poller: polling";
  Promise.all(ids.map((id) => tauri.core.invoke("poll_device_now", { deviceId: id }).catch(() => null)))
    .then(() => toast("Polled saved devices", "ok"));
});

document.getElementById("btnPollDevice").addEventListener("click", () => {
  const tauri = window.__TAURI__;
  const dev = getSelectedDevice();
  if (!tauri || !dev) return;
  document.getElementById("pollerText").textContent = "Poller: polling";
  tauri.core.invoke("poll_device_now", { deviceId: dev.id })
    .then((info) => toast(`SNMP OK: ${info.vendorProfile} (${info.rttMs} ms)`, "ok"))
    .catch((err) => toast(`SNMP poll failed: ${err}`, "crit"));
});

document.getElementById("btnSnoozeDevice").addEventListener("click", () => {
  toast("Snooze is not available yet", "warn");
});

document.getElementById("btnWalkDevice").addEventListener("click", () => {
  const dev = getSelectedDevice();
  if (!dev) return;
  document.querySelector('[data-view="mib"]').click();
  const sel = document.getElementById("mibTargetDevice");
  if (sel) sel.value = String(dev.id);
});

document.getElementById("btnDiscoverIfaces").addEventListener("click", () => {
  const tauri = window.__TAURI__;
  const dev = getSelectedDevice();
  if (!tauri || !dev) {
    toast("Select a saved device first", "warn");
    return;
  }
  toast(`Walking interfaces on ${dev.name}...`, "info");
  tauri.core.invoke("discover_device_interfaces", { deviceId: dev.id })
    .then((ifaces) => {
      const active = (ifaces || []).filter((i) => i.operStatus === "up");
      const chosen = active.length > 0 ? active.slice(0, 24) : (ifaces || []).slice(0, 12);
      if (!chosen.length) {
        toast("No interfaces returned", "warn");
        return null;
      }
      return tauri.core.invoke("add_interface_sensors", { deviceId: dev.id, interfaces: chosen })
        .then((count) => {
          toast(`Added ${count} interface sensors`, "ok");
          return tauri.core.invoke("poll_device_now", { deviceId: dev.id }).catch(() => {});
        });
    })
    .then(() => loadDeviceSensors(dev.id))
    .catch((err) => toast(`Interface discovery failed: ${err}`, "crit"));
});

function esc(value) {
  return String(value ?? "").replace(/[&<>"]/g, (ch) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[ch]));
}

function formatSensorValue(sensor) {
  if (sensor.value == null || Number.isNaN(Number(sensor.value))) return sensor.text || "—";
  const n = Number(sensor.value);
  return Math.abs(n) >= 100 ? n.toFixed(1) : n.toFixed(2);
}

function getFilteredDevices() {
  const q = document.getElementById("deviceSearch").value.trim().toLowerCase();
  const grp = document.getElementById("groupFilter").value;
  const st = document.getElementById("statusFilter").value;
  return state.devices.filter((d) => {
    if (grp !== "ALL" && d.group !== grp) return false;
    if (st !== "ALL" && d.status !== st) return false;
    if (q && !`${d.name} ${d.ip} ${d.vendor} ${d.location}`.toLowerCase().includes(q)) return false;
    return true;
  });
}

function getSelectedDevice() {
  return state.devices.find((d) => d.id === state.selectedDeviceId) || null;
}

function renderDevices() {
  const list = getFilteredDevices();
  const layout = document.getElementById("layoutMode").value;
  document.getElementById("splitLayout").classList.toggle("hidden", layout !== "split");
  document.getElementById("tilesLayout").classList.toggle("hidden", layout !== "tiles");
  document.getElementById("deviceCountLabel").textContent = `${list.length} devices`;

  const counts = { ok: 0, warn: 0, crit: 0, down: 0 };
  state.devices.forEach((d) => { if (counts[d.status] != null) counts[d.status] += 1; });
  document.getElementById("kpiTotal").textContent = state.devices.length;
  document.getElementById("kpiUp").textContent = `${counts.ok} Up`;
  document.getElementById("kpiWarn").textContent = `${counts.warn} Warn`;
  document.getElementById("kpiCrit").textContent = `${counts.crit} Crit`;
  document.getElementById("kpiDown").textContent = `${counts.down} Down`;
  const selected = getSelectedDevice();
  document.getElementById("kpiSensors").textContent = selected ? selected.sensors.length : 0;

  const tbody = document.getElementById("deviceTableBody");
  tbody.innerHTML = list.length ? list.map((d) => `
    <tr data-id="${d.id}" class="${d.id === state.selectedDeviceId ? "selected" : ""}">
      <td><strong>${esc(d.name)}</strong><div class="muted-sm">${esc(d.ip)}</div></td>
      <td><span class="status-pill ${esc(d.status)}">${esc(d.status)}</span></td>
      <td>${esc(d.vendor)}</td>
      <td>${esc(d.uptime)}</td>
      <td>${d.sensors.length}</td>
    </tr>
  `).join("") : `<tr><td colspan="5" class="muted-sm">No devices yet. Use + Add Device.</td></tr>`;

  tbody.querySelectorAll("tr[data-id]").forEach((tr) => {
    tr.addEventListener("click", () => {
      state.selectedDeviceId = Number(tr.dataset.id);
      state.selectedSensorIdx = 0;
      renderDevices();
      renderDeviceDetail();
      loadDeviceSensors(state.selectedDeviceId);
    });
  });

  const tiles = document.getElementById("tilesLayout");
  tiles.innerHTML = list.map((d) => `
    <div class="tile-card ${esc(d.status)}" data-id="${d.id}">
      <div class="tile-top">
        <span class="tile-name">${esc(d.name)}</span>
        <span class="status-pill ${esc(d.status)}">${esc(d.status)}</span>
      </div>
      <div class="tile-ip">${esc(d.ip)} · ${esc(d.vendor)}</div>
      <div class="tile-metrics">
        <span>Uptime: <strong>${esc(d.uptime)}</strong></span>
        <span>Sensors: <strong>${d.sensors.length}</strong></span>
      </div>
    </div>
  `).join("");
  tiles.querySelectorAll(".tile-card").forEach((card) => {
    card.addEventListener("click", () => {
      state.selectedDeviceId = Number(card.dataset.id);
      document.getElementById("layoutMode").value = "split";
      renderDevices();
      renderDeviceDetail();
      loadDeviceSensors(state.selectedDeviceId);
    });
  });
}

function renderDeviceDetail() {
  const d = getSelectedDevice();
  const gauges = document.getElementById("detailGauges");
  if (gauges) gauges.classList.add("hidden");
  if (!d) {
    document.getElementById("detailName").textContent = "No device";
    document.getElementById("detailStatusPill").textContent = "—";
    document.getElementById("detailStatusPill").className = "status-pill";
    document.getElementById("detailVersion").textContent = "SNMP";
    document.getElementById("detailMeta").textContent = "Add a device to start polling.";
    document.getElementById("sensorTableBody").innerHTML = `<tr><td colspan="4" class="muted-sm">No sensors.</td></tr>`;
    document.getElementById("chartTitle").textContent = "No sensor selected";
    document.getElementById("chartSub").textContent = "History appears after a sensor is polled.";
    state.series = [];
    drawChart();
    return;
  }

  document.getElementById("detailName").textContent = d.name;
  const pill = document.getElementById("detailStatusPill");
  pill.textContent = d.status;
  pill.className = `status-pill ${d.status}`;
  document.getElementById("detailVersion").textContent = d.snmp || "SNMP";
  document.getElementById("detailMeta").textContent = [d.ip, d.vendor, d.location, `Uptime ${d.uptime}`].filter(Boolean).join(" · ");

  const body = document.getElementById("sensorTableBody");
  body.innerHTML = d.sensors.length ? d.sensors.map((s, idx) => `
    <tr data-idx="${idx}" class="${idx === state.selectedSensorIdx ? "selected" : ""}">
      <td><strong>${esc(s.name)}</strong></td>
      <td>${esc(formatSensorValue(s))}</td>
      <td>${esc(s.unit || "")}</td>
      <td><code>${esc(s.oid)}</code></td>
    </tr>
  `).join("") : `<tr><td colspan="4" class="muted-sm">No sensors yet. Use Discover Interfaces, or add one from a MIB walk.</td></tr>`;

  body.querySelectorAll("tr[data-idx]").forEach((tr) => {
    tr.addEventListener("click", () => {
      state.selectedSensorIdx = Number(tr.dataset.idx);
      renderDeviceDetail();
    });
  });

  const sensor = d.sensors[state.selectedSensorIdx] || d.sensors[0];
  if (sensor) {
    document.getElementById("chartTitle").textContent = sensor.name;
    document.getElementById("chartSub").textContent = `${sensor.oid} · ${formatSensorValue(sensor)} ${sensor.unit || ""}`.trim();
  } else {
    document.getElementById("chartTitle").textContent = "No sensor selected";
    document.getElementById("chartSub").textContent = "Discover interfaces to start a history chart.";
    state.series = [];
  }
  drawChart();
  if (sensor) loadSensorHistory();
}

function drawChart() {
  const canvas = document.getElementById("trafficChart");
  if (!canvas || !canvas.parentElement) return;
  const rect = canvas.parentElement.getBoundingClientRect();
  if (rect.width < 10) return;
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.floor(rect.width * dpr);
  canvas.height = Math.floor(rect.height * dpr);
  const ctx = canvas.getContext("2d");
  ctx.scale(dpr, dpr);

  const w = rect.width, h = rect.height;
  const pad = { l: 48, r: 12, t: 10, b: 22 };
  const plotW = w - pad.l - pad.r;
  const plotH = h - pad.t - pad.b;
  const cs = getComputedStyle(document.documentElement);
  const gridCol = cs.getPropertyValue("--chart-grid").trim();
  const labelCol = cs.getPropertyValue("--chart-label").trim();
  const lineCol = cs.getPropertyValue("--rx").trim();
  const series = state.series.filter((v) => Number.isFinite(v));

  ctx.clearRect(0, 0, w, h);
  const maxVal = Math.max(1, ...(series.length ? series : [1])) * 1.15;
  ctx.strokeStyle = gridCol;
  ctx.fillStyle = labelCol;
  ctx.font = "11px Segoe UI, sans-serif";
  ctx.lineWidth = 1;
  for (let i = 0; i <= 4; i++) {
    const y = pad.t + (plotH * i) / 4;
    ctx.beginPath(); ctx.moveTo(pad.l, y); ctx.lineTo(w - pad.r, y); ctx.stroke();
    ctx.fillText(String(Math.round(maxVal * (1 - i / 4))), 4, y + 4);
  }
  if (series.length < 2) return;
  ctx.beginPath();
  series.forEach((v, i) => {
    const x = pad.l + (i / (series.length - 1)) * plotW;
    const y = pad.t + plotH - (v / maxVal) * plotH;
    if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
  });
  ctx.strokeStyle = lineCol;
  ctx.lineWidth = 2;
  ctx.stroke();
}

function renderAlerts() {
  document.getElementById("navAlertBadge").classList.add("hidden");
  document.getElementById("activeAlertCount").textContent = "0";
  document.getElementById("kpiAlerts").textContent = "0";
  document.getElementById("alertsTableBody").innerHTML = `<tr><td colspan="6" class="muted-sm">No active alerts.</td></tr>`;
  document.getElementById("rulesTableBody").innerHTML = `<tr><td colspan="6" class="muted-sm">No alert rules yet.</td></tr>`;
  document.getElementById("channelsGrid").innerHTML = `<div class="muted-sm">No notification channels yet.</div>`;
}

function trapListenerLabel() {
  const listener = state.trapListener;
  if (listener.error) return `Trap listener error: ${listener.error}`;
  if (listener.bound) return `Listening on UDP ${listener.port}`;
  if (listener.enabled) return `Trap listener starting on UDP ${listener.port}`;
  return "Trap listener is off";
}

function formatTrapVarbinds(raw) {
  try {
    const rows = JSON.parse(raw || "[]");
    if (!Array.isArray(rows) || !rows.length) return "—";
    return rows
      .slice(0, 4)
      .map((row) => `${row.oid}=${row.value}`)
      .join("; ");
  } catch {
    return raw || "—";
  }
}

function renderTraps() {
  const query = (document.getElementById("trapSearch").value || "").trim().toLowerCase();
  const rows = state.traps.filter((trap) => {
    if (!query) return true;
    const haystack = [
      trap.sourceIp,
      trap.deviceName,
      trap.snmpVersion,
      trap.trapOid,
      trap.resolvedName,
      trap.varbindsJson
    ].join(" ").toLowerCase();
    return haystack.includes(query);
  });
  const badge = document.getElementById("navTrapBadge");
  badge.textContent = String(state.traps.length);
  badge.classList.toggle("hidden", state.traps.length === 0);
  document.getElementById("kpiTraps").textContent = String(state.traps.length);
  document.getElementById("trapListenerText").textContent = trapListenerLabel();
  document.getElementById("trapsTableBody").innerHTML = rows.length
    ? rows.map((trap) => `
      <tr>
        <td>${esc(formatTrapTime(trap.receivedUtc))}</td>
        <td><span class="status-pill ${esc(trap.severity)}">${esc(trap.severity)}</span></td>
        <td>${esc(trap.deviceName || trap.sourceIp)} <span class="muted-sm">${esc(trap.snmpVersion)}</span></td>
        <td>${esc(trap.resolvedName || trap.trapOid)}</td>
        <td><code>${esc(trap.trapOid)}</code></td>
        <td>${esc(formatTrapVarbinds(trap.varbindsJson))}</td>
        <td class="muted-sm">—</td>
      </tr>`).join("")
    : `<tr><td colspan="7" class="muted-sm">${state.trapListener.bound ? "No traps received yet." : esc(trapListenerLabel())}</td></tr>`;
}

function formatTrapTime(iso) {
  const when = new Date(iso);
  if (Number.isNaN(when.getTime())) return iso || "—";
  return when.toLocaleString();
}

function renderMib() {
  const sel = document.getElementById("mibTargetDevice");
  const current = sel.value;
  sel.innerHTML = state.devices.map((d) => `<option value="${d.id}">${esc(d.name)} (${esc(d.ip)})</option>`).join("");
  if (current && [...sel.options].some((o) => o.value === current)) sel.value = current;

  const tree = document.getElementById("mibTree");
  const activeOid = document.getElementById("mibOidInput").value.trim();
  tree.innerHTML = state.mibTree.map((n) => `
    <div class="mib-node ${n.oid === activeOid ? "active" : ""}" data-oid="${n.oid}">
      <span>${esc(n.name)}</span>
      <span class="muted-sm">${esc(n.oid)}</span>
    </div>
  `).join("");
  tree.querySelectorAll(".mib-node").forEach((node) => {
    node.addEventListener("click", () => {
      document.getElementById("mibOidInput").value = node.dataset.oid;
      renderMib();
    });
  });

  const count = document.getElementById("mibResultCount");
  count.textContent = state.mibWalkResults.length ? `${state.mibWalkResults.length} varbinds` : "No walk yet";
  document.getElementById("mibResultsBody").innerHTML = state.mibWalkResults.length
    ? state.mibWalkResults.map((r) => `
      <tr>
        <td><strong>${esc(r.sym)}</strong></td>
        <td><code>${esc(r.oid)}</code></td>
        <td><span class="chip">${esc(r.type)}</span></td>
        <td>${esc(r.val)}</td>
        <td></td>
      </tr>`).join("")
    : `<tr><td colspan="5" class="muted-sm">Choose a device and OID, then run Walk.</td></tr>`;
}

document.getElementById("trapSearch").addEventListener("input", renderTraps);

document.getElementById("btnRunWalk").addEventListener("click", () => {
  const tauri = window.__TAURI__;
  const targetId = Number(document.getElementById("mibTargetDevice").value);
  const dev = state.devices.find((d) => d.id === targetId);
  const baseOid = document.getElementById("mibOidInput").value.trim();
  if (!tauri || !dev || !baseOid) {
    toast("Select a saved device and an OID", "warn");
    return;
  }
  tauri.core.invoke("snmp_walk", {
    address: dev.ip,
    credentialProfileId: dev.credentialProfileId || null,
    baseOid,
    maxResults: 100
  }).then((rows) => {
    state.mibWalkResults = (rows || []).map((r) => ({
      sym: r.symbolicName || r.oid,
      oid: r.oid,
      type: r.valueType,
      val: r.value
    }));
    renderMib();
    toast(`Walk returned ${state.mibWalkResults.length} varbinds`, "ok");
  }).catch((err) => toast(`SNMP walk failed: ${err}`, "crit"));
});

function mapDevice(dto, previous) {
  return {
    id: dto.id,
    credentialProfileId: dto.credentialProfileId ?? null,
    name: dto.displayName || dto.address,
    ip: dto.address,
    group: dto.groupTag || "Ungrouped",
    status: dto.status || "unknown",
    vendor: dto.vendorProfile || "—",
    snmp: "SNMP",
    location: dto.sysLocation || dto.sysName || "",
    uptime: dto.uptimeText || "—",
    sensors: previous?.sensors || []
  };
}

function syncFromBackend() {
  const tauri = window.__TAURI__;
  if (!tauri) return Promise.resolve();
  return tauri.core.invoke("get_dashboard").then((dto) => {
    if (dto?.uiTheme) {
      const pref = dto.uiTheme === "system"
        ? (window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark")
        : dto.uiTheme;
      document.documentElement.setAttribute("data-theme", pref);
    }
    state.trapListener = {
      enabled: !!dto?.trapListenerEnabled,
      port: dto?.trapListenerPort || 1162,
      bound: !!dto?.trapListenerBound,
      error: dto?.trapListenerError || null
    };
    const previous = new Map(state.devices.map((d) => [d.id, d]));
    state.devices = (dto?.devices || []).map((d) => mapDevice(d, previous.get(d.id)));
    if (!state.devices.some((d) => d.id === state.selectedDeviceId)) {
      state.selectedDeviceId = state.devices[0]?.id ?? null;
      state.selectedSensorIdx = 0;
    }
    document.getElementById("pollerText").textContent = state.devices.length ? "Poller: live" : "Poller: idle";
    return tauri.core.invoke("list_traps").catch(() => []);
  }).then((rows) => {
    if (!Array.isArray(rows)) return;
    state.traps = rows;
    renderAll();
    if (state.selectedDeviceId != null) return loadDeviceSensors(state.selectedDeviceId);
  }).catch((err) => toast(`Could not load devices: ${err}`, "crit"));
}

function loadDeviceSensors(deviceId) {
  const tauri = window.__TAURI__;
  if (!tauri || deviceId == null) return Promise.resolve();
  return tauri.core.invoke("get_device_sensors", { deviceId }).then((rows) => {
    const dev = state.devices.find((d) => d.id === deviceId);
    if (!dev) return;
    dev.sensors = (rows || []).map((s) => ({
      id: s.id,
      name: s.name,
      oid: s.oid,
      unit: s.unit,
      value: s.numericValue,
      text: s.textValue,
      ok: s.ok
    }));
    if (state.selectedSensorIdx >= dev.sensors.length) state.selectedSensorIdx = 0;
    renderDevices();
    renderDeviceDetail();
  }).catch(() => {});
}

function loadSensorHistory() {
  const tauri = window.__TAURI__;
  const dev = getSelectedDevice();
  const sensor = dev?.sensors?.[state.selectedSensorIdx];
  if (!tauri || !sensor?.id) {
    state.series = [];
    drawChart();
    return;
  }
  tauri.core.invoke("get_sensor_history", { sensorId: sensor.id, rangeMinutes: state.chartRange })
    .then((points) => {
      state.series = (points || []).map((p) => Number(p[1])).filter((n) => Number.isFinite(n));
      drawChart();
    })
    .catch(() => {});
}

function renderAll() {
  renderDevices();
  renderDeviceDetail();
  renderAlerts();
  renderTraps();
  renderMib();
}

window.addEventListener("resize", drawChart);

(function initTauriBridge() {
  const tauri = window.__TAURI__;
  if (!tauri) {
    renderAll();
    return;
  }
  try {
    const win = tauri.window.getCurrentWindow();
    document.getElementById("winMin")?.addEventListener("click", () => win.minimize());
    document.getElementById("winMax")?.addEventListener("click", () => win.toggleMaximize());
    document.getElementById("winClose")?.addEventListener("click", () => win.close());
  } catch (err) {
    console.warn("Tauri window bridge unavailable:", err);
  }
  document.getElementById("toggleTheme")?.addEventListener("click", () => {
    const cur = document.documentElement.getAttribute("data-theme") || "dark";
    tauri.core.invoke("set_ui_theme", { uiTheme: cur }).catch(() => {});
  });
  refreshCredentials();
  syncFromBackend();
  tauri.event.listen("dashboard-dirty", () => syncFromBackend());
})();
