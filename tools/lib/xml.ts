import { readFileSync } from "node:fs";

type XmlPathStep = readonly [tag: string, attribute?: string, value?: string];

function* selectNodes(candidates: Iterable<XmlElement>, steps: XmlPathStep[], index = 0): Generator<XmlElement> {
  const [tag, attribute, value] = steps[index];
  for (const node of candidates) {
    if (tag !== "*" && node.tag !== tag) continue;
    if (attribute && node.get(attribute) !== value) continue;
    if (index + 1 === steps.length) yield node;
    else yield* selectNodes(node.children, steps, index + 1);
  }
}

/** The ElementTree subset used by the untouched GameMaker XML export. */
export class XmlElement {
  children: XmlElement[] = [];
  text: string | null = null;
  tail: string | null = null;

  constructor(public tag: string, public attrib: Record<string, string> = {}) {}

  get attributes(): Record<string, string> { return this.attrib; }
  get(name: string, fallback: string | null = null): string | null {
    return Object.hasOwn(this.attrib, name) ? this.attrib[name] : fallback;
  }
  *iter(tag?: string): Generator<XmlElement> {
    if (tag === undefined || tag === "*" || tag === this.tag) yield this;
    for (const child of this.children) yield* child.iter(tag);
  }
  private *select(path: string): Generator<XmlElement> {
    if (path === ".") {
      yield this;
      return;
    }
    const descendant = path.startsWith(".//") || path.startsWith("//");
    const parts = path.replace(/^\.\/\//, "").replace(/^\/\//, "").replace(/^\.\//, "").split("/");
    const steps = parts.map((part): XmlPathStep => {
      const match = /^([^\[]+)(?:\[@([^=\]]+)=(['"])(.*?)\3\])?$/.exec(part);
      if (!match) throw new Error(`Unsupported XML path: ${path}`);
      return [match[1], match[2], match[4]];
    });
    if (descendant) {
      const nodes = this.iter();
      nodes.next(); // Skip the current element itself.
      yield* selectNodes(nodes, steps);
    } else {
      yield* selectNodes(this.children, steps);
    }
  }
  findAll(path: string): XmlElement[] { return [...this.select(path)]; }
  find(path: string): XmlElement | null {
    for (const node of this.select(path)) return node;
    return null;
  }
  findText(path: string, fallback: string): string;
  findText(path: string, fallback?: string | null): string | null;
  findText(path: string, fallback: string | null = null): string | null {
    const node = this.find(path);
    return node ? node.text ?? "" : fallback;
  }
}

function fromBunNode(node: Bun.XML.Node): XmlElement {
  const element = new XmlElement(node.name, node.attributes);
  let lastChild: XmlElement | undefined;
  for (const child of node.children) {
    if (typeof child === "string") {
      if (lastChild) lastChild.tail = (lastChild.tail ?? "") + child;
      else element.text = (element.text ?? "") + child;
    } else if ("name" in child) {
      lastChild = fromBunNode(child);
      element.children.push(lastChild);
    }
  }
  return element;
}

export function parseXml(raw: string | Uint8Array): XmlElement {
  const source = typeof raw === "string" ? raw : new TextDecoder("utf-8", { fatal: true }).decode(raw);
  // Bun omits the DOCTYPE from its tree. Skip prolog comments and processing
  // instructions so a declaration mentioned inside game code stays literal.
  for (const [token] of source.matchAll(/<!--[\s\S]*?-->|<\?[\s\S]*?\?>|<!DOCTYPE|</g)) {
    if (token === "<") break;
    if (token === "<!DOCTYPE") throw new Error("XML document type declarations are unsupported");
  }
  return fromBunNode(Bun.XML.parse(source, { compact: false }));
}

export function readXml(path: string): XmlElement { return parseXml(readFileSync(path)); }

export function serializeXml(element: XmlElement): string {
  const escapeText = (value: string) => value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const escapeAttribute = (value: string) => escapeText(value).replace(/"/g, "&quot;").replace(/\t/g, "&#09;").replace(/\n/g, "&#10;").replace(/\r/g, "&#13;");
  const attributes = Object.entries(element.attrib).map(([key, value]) => ` ${key}="${escapeAttribute(value)}"`).join("");
  const body = escapeText(element.text ?? "") + element.children.map(serializeXml).join("");
  return (body ? `<${element.tag}${attributes}>${body}</${element.tag}>` : `<${element.tag}${attributes} />`) + escapeText(element.tail ?? "");
}
