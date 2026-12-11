// The page hosting the app opens another project between a project's first save and the hand-over of the saved file:
// the page still gets the saved project, as its document (`saveAs: true`).
// Runs in page host mode (`data-host="page"` on the canvas, packaging/web/README.md).
export async function checkHostSave({ send, evaluate, navigate, url }) {
  const report = { gates: {}, cases: [] };
  // The app looks for `data-host` when it starts, from a module script: after the document is parsed, so after this.
  const { identifier } = await send("Page.addScriptToEvaluateOnNewDocument", {
    source: `addEventListener("readystatechange", () => {
      const canvas = document.getElementById("veloce_canvas");
      if (document.readyState !== "interactive" || !canvas) return;
      canvas.dataset.host = "page";
      window.__saves = [];
      canvas.addEventListener("veloce:save", (e) => window.__saves.push({ name: e.detail.name, saveAs: e.detail.saveAs, text: new TextDecoder().decode(e.detail.bytes) }));
    }, true);`,
  });
  try {
    await navigate(url);
    await evaluate('veloce.execute("file.newProject", {name: "Incoming"})');
    await evaluate('veloce.execute("file.newBin", {name: "Incoming bin"})');
    await evaluate('veloce.execute("file.saveAs", {path: "/projects/Incoming source.veloce"})');
    await evaluate('(async () => { window.__incoming = (await veloce.readFile("/projects/Incoming source.veloce")).slice(); })()');
    for (const [key, project, incoming] of [["sameName", "Cut", "Cut"], ["otherName", "Edit", "Trailer"]]) {
      await evaluate(`veloce.execute("file.newProject", {name: ${JSON.stringify(project)}})`);
      await evaluate('veloce.execute("file.newBin", {name: "Saved bin"})');
      await evaluate('veloce.request("ui.menu.invoke", {id: "file.closeProject"})');
      const seen = await evaluate(`(async () => {
        window.__saves.length = 0;
        const answered = veloce.request("ui.dialog.confirm", {dialog: "top", choice: "save"});
        const deadline = performance.now() + 30000;
        while (!veloce.files().some((f) => f.path === ${JSON.stringify(`/projects/${project}.veloce`)})) {
          if (performance.now() > deadline) throw new Error("the prompt saved nothing");
          await new Promise(requestAnimationFrame);
        }
        const savesBefore = window.__saves.length;
        document.getElementById("veloce_canvas").dispatchEvent(new CustomEvent("veloce:open", {detail: {name: ${JSON.stringify(`${incoming}.veloce`)}, bytes: window.__incoming}}));
        await answered;
        while (!JSON.stringify(await veloce.execute("project.inspect")).includes("Incoming bin") || !window.__saves.length) {
          if (performance.now() > deadline) throw new Error("the page's project never opened, or nothing was saved");
          await new Promise(requestAnimationFrame);
        }
        return {savesBefore, saves: window.__saves.map((s) => ({name: s.name, saveAs: s.saveAs, saved: s.text.includes("Saved bin"), incoming: s.text.includes("Incoming bin")}))};
      })()`);
      report.cases.push({ key, ...seen });
      // opened in time to be mistaken for the save: otherwise this shows nothing
      report.gates[`${key}Between`] = seen.savesBefore === 0;
      const [save] = seen.saves;
      report.gates[`${key}Bytes`] = seen.saves.length === 1 && save.name === `${project}.veloce` && save.saved && !save.incoming;
      report.gates[`${key}SaveAs`] = save.saveAs === true;
    }
  } finally {
    await send("Page.removeScriptToEvaluateOnNewDocument", { identifier });
  }
  report.ok = Object.values(report.gates).every(Boolean);
  return report;
}
