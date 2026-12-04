#!/usr/bin/env bun
/** Export Classic literal templates and their source conditions, without running GML. */
import { mkdirSync, readFileSync, readdirSync } from "node:fs";
import { dirname, join, relative, basename } from "node:path";
import { readXml } from "./lib/xml.ts";
import { integer, parseExportArgs, writeJsonArtifact } from "./lib/common.ts";
import { sha256Bytes } from "./lib/files.ts";

interface Token {
  text: string;
  start: number;
  end: number;
  line: number;
}

interface LiteralRecord {
  line: number;
  variable: string;
  value: string;
  context: string[];
  source_line: string;
  case?: number;
  kind: string;
}

interface TemplateScript {
  source: string;
  source_sha256: string;
  selection_source: string;
  records: LiteralRecord[];
}

const CONTROL_STATEMENTS = new Set(["if", "switch", "for", "while", "with", "repeat"]);
const STATEMENT_BOUNDARIES = new Set([";", "}", "{"]);

export class LiteralParser {
  private readonly tokens: Token[] = [];
  private readonly sourceLines: string[];
  private readonly records: LiteralRecord[] = [];
  private cursor = 0;

  constructor(private readonly source: string) {
    this.sourceLines = source.split(/\r\n|[\n\r\v\f\x1c-\x1e\x85\u2028\u2029]/);
    const pattern = /(\/\*[\s\S]*?\*\/|\/\/[^\n]*)|("[^"\n]*"|'[^'\n]*')|([A-Za-z_][A-Za-z_0-9]*)|(\s+)|([\s\S])/g;
    let line = 1;
    for (const match of source.matchAll(pattern)) {
      const text = match[0];
      if (match[1] || match[4]) {
        line += text.split("\n").length - 1;
        continue;
      }
      this.tokens.push({ text, start: match.index, end: match.index + text.length, line });
    }
  }

  private peek(): string | null {
    return this.tokens[this.cursor]?.text ?? null;
  }

  private consume(): Token {
    const token = this.tokens[this.cursor];
    if (!token) throw new Error("Unexpected end of template source");
    this.cursor++;
    return token;
  }

  private condition(): string {
    if (this.peek() !== "(") throw new Error("Expected parenthesized condition");
    const { start } = this.consume();
    let depth = 1;
    while (this.peek() !== null) {
      const { text, end } = this.consume();
      if (text === "(") depth++;
      if (text === ")") depth--;
      if (depth === 0) return this.source.slice(start, end);
    }
    throw new Error("Unclosed condition");
  }

  private block(context: string[]): void {
    this.consume();
    let activeCase: string | undefined;
    for (let next = this.peek(); next !== null && next !== "}"; next = this.peek()) {
      if (next === "case" || next === "default") {
        const { start } = this.consume();
        while (this.peek() !== null && this.peek() !== ":") this.consume();
        const { end } = this.consume();
        activeCase = this.source.slice(start, end);
      } else {
        this.statement(activeCase === undefined ? context : [...context, activeCase]);
      }
    }
    if (this.peek() === "}") this.consume();
  }

  private statement(context: string[]): void {
    const next = this.peek();
    if (next === "{") {
      this.block(context);
      return;
    }
    if (next !== null && CONTROL_STATEMENTS.has(next)) {
      const { text: keyword } = this.consume();
      this.statement([...context, keyword + this.condition()]);
      if (keyword === "if" && this.peek() === "else") {
        this.consume();
        this.statement([...context, "else"]);
      }
      return;
    }

    const start = this.cursor;
    for (let token = this.peek(); token !== null && !STATEMENT_BOUNDARIES.has(token); token = this.peek()) {
      this.consume();
    }
    const end = this.cursor;
    if (this.peek() === ";") this.consume();
    else if (this.peek() === "{") this.block([...context, "unknown"]);
    this.captureLiteral(start, end, context);
  }

  private captureLiteral(start: number, end: number, context: string[]): void {
    let assignment = end - 1;
    for (; assignment > start; assignment--) {
      const { text } = this.tokens[assignment];
      if (text !== "+" && text[0] !== '"' && text[0] !== "'") break;
    }
    if (assignment <= start || assignment === end - 1 || this.tokens[assignment].text !== "=") return;
    const { text: variable, line } = this.tokens[assignment - 1];
    if (!/^(?:strTemp|strObs[1234]?)$/.test(variable)) return;

    const fragments = [];
    for (let index = assignment + 1; index < end; index++) {
      const { text } = this.tokens[index];
      if (text !== "+") fragments.push(text.slice(1, -1));
    }
    const caseLabel = context.findLast(value => value.startsWith("case") && /\d+/.test(value));
    const caseNumber = caseLabel?.match(/\d+/)?.[0];
    this.records.push({
      line,
      variable,
      value: fragments.join(""),
      context: [...context],
      source_line: this.sourceLines[line - 1].trim(),
      ...(caseNumber === undefined ? {} : { case: Number(caseNumber) }),
      kind: classify(variable, context),
    });
  }

  parse(): LiteralRecord[] {
    while (this.peek() !== null) {
      const position = this.cursor;
      this.statement([]);
      if (this.cursor === position) throw new Error("Unexpected closing brace in template source");
    }
    return this.records;
  }
}

export function classify(variable: string, context: string[]): string {
  if (variable.startsWith("strObs")) {
    for (const condition of context) {
      const match = /tile\s*==\s*"(.)"/.exec(condition);
      if (match) return `obstacle_${match[1]}`;
    }
    return "obstacle_default";
  }
  for (const condition of context) {
    if (condition.includes("global.startRoomX")) return "start";
    if (condition.includes("global.endRoomX")) return "end";
    if (/roomPath\s*==\s*0/.test(condition)) return /roomPath\s*==\s*1/.test(condition) ? "main" : "side";
    const match = /roomPath\s*==\s*(\d+)/.exec(condition);
    if (match) return ({ 1: "main", 3: "landing", 4: "shop_left", 5: "shop_right" } as Record<number, string>)[Number(match[1])] ?? `special_${match[1]}`;
    if (/y\s*<\s*480/.test(condition)) return "boss_upper";
  }
  return context.length ? "drop" : "default";
}

export function exportTemplates(reference: string) {
  const scripts: Record<string, TemplateScript> = {};
  const directory = join(reference, "Scripts", "Level Generation");
  for (const filename of readdirSync(directory).filter(value => /^scrRoomGen.*\.gml$/.test(value)).sort()) {
    const path = join(directory, filename);
    const raw = readFileSync(path);
    const source = new TextDecoder("utf-8", { fatal: true }).decode(raw).replace(/^\uFEFF/, "").replace(/\r\n/g, "\n");
    const dataSource = source.split("// Generate the tiles", 1)[0];
    const records = new LiteralParser(dataSource).parse();
    const name = basename(path, ".gml");
    for (const record of records) {
      if (record.variable === "strTemp" && record.value.length !== 80) throw new Error(`Invalid room literal in ${path}:${record.line}`);
      if (name === "scrRoomGen5" && record.kind === "drop") record.kind = "boss_lower";
    }
    scripts[name] = {
      source: relative(reference, path).replaceAll("\\", "/"),
      source_sha256: sha256Bytes(raw),
      selection_source: dataSource,
      records,
    };
  }
  const root = readXml(join(reference, "Rooms", "rTitle.xml"));
  const size = root.find("size")!;
  const title = {
    source: "Rooms/rTitle.xml", width: integer(size.get("width")), height: integer(size.get("height")), speed: integer(root.findText("speed")),
    instances: root.findAll("instances/instance").map(node => {
      const position = node.find("position")!;
      return {
        object: node.findText("object"),
        x: integer(position.get("x")),
        y: integer(position.get("y")),
        creation_code: node.findText("creationCode", ""),
      };
    }),
    create_code: readXml(join(reference, "Objects", "oTitle.events", "Create.xml")).findAll(".//argument[@kind='STRING']").map(node => node.text || "").join("\n"),
  };
  return { schema_version: 1, tile_size: 16, room_width: 10, room_height: 8, obstacle_width: 5, obstacle_height: 3, scripts, title };
}

if (import.meta.main) {
  try {
    const args = parseExportArgs({ reference: "references/classic-1.1", output: "assets/generation.json" }, "Export Classic room/obstacle literals with source conditions");
    const data = exportTemplates(args.reference);
    const output = args.output;
    if (!args.check) mkdirSync(dirname(output), { recursive: true });
    writeJsonArtifact(output, data, args.check, { ensureAscii: false });
    const scripts = Object.values(data.scripts);
    const count = scripts.reduce((sum, script) => sum + script.records.length, 0);
    console.log(`${args.check ? "Verified" : "Exported"} ${count} literals from ${scripts.length} scripts and ${data.title.instances.length} title instances`);
  } catch (error) {
    console.error(error instanceof Error ? error.message : error);
    process.exitCode = 1;
  }
}
