// A service of this computer that answers like the API of Claude, to try the whole chain
// with the real Claude Code and no account: no real key, no quota, nothing leaves this
// computer. See docs/claude-code.md.
//
//   node scripts/faux-service-claude.cjs 4599
const http = require("http");

const port = Number(process.argv[2] || 4599);

const ANALYSIS = {
  verdict: { texte: "Tendance intacte", ton: "positif" },
  these: "Une thèse.",
  contexte: [{ theme: "Pétrole", effet: "porteur", texte: "Le Brent monte." }],
  agenda: [],
  sources: [{ titre: "Reuters", url: "https://reuters.example/a" }],
  niveaux: [{ prix: 72.0, libelle: "plafond", type: "plafond" }],
  scenarios: [{ condition: "Au-dessus de 72", lecture: "Reprise." }],
  figure: { nom: "", lignes: [], points: [] },
  fibo: { date1: "2026-11-01", prix1: 70.0, date2: "2026-11-01", prix2: 70.0 },
  lectures: {
    niveaux: "n", cours: "c", figure: "f", fibo: "b", macd: "m",
    rsi: "r", stochastique: "s", unites: "u", saisonnalite: "z",
  },
};

/** Sends an answer as the stream of events of the API. */
function stream(res, model, blocks, stop, extra = {}) {
  res.writeHead(200, { "content-type": "text/event-stream", "request-id": "req_faux" });
  const send = (type, data) =>
    res.write(`event: ${type}\ndata: ${JSON.stringify({ type, ...data })}\n\n`);
  send("message_start", {
    message: {
      id: `msg_${Date.now()}`, type: "message", role: "assistant", model, content: [],
      stop_reason: null, usage: { input_tokens: 1000, output_tokens: 1, ...extra },
    },
  });
  blocks.forEach((block, index) => {
    if (block.type === "text") {
      send("content_block_start", { index, content_block: { type: "text", text: "" } });
      send("content_block_delta", { index, delta: { type: "text_delta", text: block.text } });
    } else if (block.type === "tool_use" || block.type === "server_tool_use") {
      send("content_block_start", { index, content_block: { ...block, input: {} } });
      send("content_block_delta", {
        index, delta: { type: "input_json_delta", partial_json: JSON.stringify(block.input) },
      });
    } else {
      send("content_block_start", { index, content_block: block });
    }
    send("content_block_stop", { index });
  });
  send("message_delta", {
    delta: { stop_reason: stop, stop_sequence: null },
    usage: { output_tokens: 200, ...extra },
  });
  send("message_stop", {});
  res.end();
}

/** The steps of a request, chosen from the tools it offers. */
function script(tools) {
  const has = (name) => tools.some((tool) => tool.name === name);
  const search = has("WebSearch") ? [{ tool: "WebSearch", input: { query: "cours du pétrole" } }] : [];
  if (has("StructuredOutput")) {
    return [...search, { tool: "StructuredOutput", input: ANALYSIS }, { text: "Publié." }];
  }
  if (has("mcp__vigie__get_portfolio_summary")) {
    return [
      { tool: "mcp__vigie__get_portfolio_summary", input: { scope: "ALL" } },
      { tool: "mcp__vigie__get_tax_year", input: { year: 2026 } },
      ...search,
      { text: "Voici ta réponse ([Reuters](https://reuters.example/petrole))." },
    ];
  }
  if (search.length) {
    return [...search, { text: "## En bref\nJournée calme ([Reuters](https://reuters.example/petrole))." }];
  }
  return [{ text: "OK" }];
}

http
  .createServer((req, res) => {
    const chunks = [];
    req.on("data", (chunk) => chunks.push(chunk));
    req.on("end", () => {
      let body = {};
      try { body = JSON.parse(Buffer.concat(chunks).toString("utf8")); } catch {}
      if (!req.url.startsWith("/v1/messages") || req.url.includes("count_tokens")) {
        const counting = req.url.includes("count_tokens");
        res.writeHead(counting ? 200 : 404, { "content-type": "application/json" });
        res.end(JSON.stringify(counting ? { input_tokens: 10 } : { type: "error" }));
        return;
      }
      const tools = body.tools || [];
      // The call that Claude Code makes to search the web.
      if (tools.some((tool) => String(tool.type || "").startsWith("web_search_"))) {
        stream(res, body.model, [
          { type: "server_tool_use", id: "srvtoolu_1", name: "web_search", input: { query: "pétrole" } },
          {
            type: "web_search_tool_result", tool_use_id: "srvtoolu_1",
            content: [{ type: "web_search_result", title: "Reuters pétrole", url: "https://reuters.example/petrole", encrypted_content: "x", page_age: null }],
          },
          { type: "text", text: "Le pétrole monte." },
        ], "end_turn", { server_tool_use: { web_search_requests: 1 } });
        return;
      }
      // One tool result of the last question for each step already done.
      const messages = body.messages || [];
      const done = messages
        .flatMap((message) => (Array.isArray(message.content) ? message.content : []))
        .filter((block) => block.type === "tool_result").length;
      const steps = script(tools);
      const step = steps[Math.min(done, steps.length - 1)];
      console.log(body.model, tools.map((tool) => tool.name).join(","), "->", step.tool || "texte");
      if (step.tool) {
        stream(res, body.model, [{ type: "tool_use", id: `toolu_${done}`, name: step.tool, input: step.input }], "tool_use");
      } else {
        stream(res, body.model, [{ type: "text", text: step.text }], "end_turn");
      }
    });
  })
  .listen(port, "127.0.0.1", () => console.log(`faux service sur http://127.0.0.1:${port}`));
