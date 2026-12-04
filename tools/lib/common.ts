import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { jsonDocument, type PythonJsonOptions } from "./python_json.ts";

type OptionValues<Defaults> = { [Key in keyof Defaults]: string };

export function parseExportArgs<Defaults extends Record<string, string>>(
  defaults: Defaults,
  description: string,
  argv = process.argv.slice(2),
): OptionValues<Defaults> & { check: boolean } {
  const values: OptionValues<Defaults> = { ...defaults };
  let check = false;
  function fail(message: string): never {
    console.error(message);
    process.exit(2);
  }
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--help" || arg === "-h") {
      const options = Object.entries(defaults).map(([key, value]) => `--${key} VALUE (default: ${value})`);
      console.log([description, "", ...options, "--check"].join("\n"));
      process.exit(0);
    }
    if (!arg.startsWith("--")) fail(`unrecognized argument: ${arg}`);
    const equal = arg.indexOf("=");
    const name = arg.slice(2, equal < 0 ? undefined : equal);
    if (name === "check") {
      if (equal >= 0) fail("argument --check: ignored explicit argument");
      check = true;
      continue;
    }
    if (!Object.hasOwn(defaults, name)) fail(`unrecognized argument: ${arg}`);

    const value = equal >= 0 ? arg.slice(equal + 1) : argv[++i];
    if (value === undefined || (equal < 0 && value.startsWith("--"))) {
      fail(`argument --${name}: expected one argument`);
    }
    values[name as keyof Defaults] = value;
  }
  return { ...values, check };
}

export function writeJsonArtifact(output: string, data: unknown, check: boolean, options?: PythonJsonOptions): void {
  const contents = jsonDocument(data, options);
  if (check) {
    if (!existsSync(output) || readFileSync(output, "utf8").replace(/\r\n?/g, "\n") !== contents) {
      console.error(`${output} is out of date`);
      process.exit(1);
    }
  } else writeFileSync(output, contents);
}

export function integer(value: string | undefined | null): number {
  if (value === undefined || value === null || !/^[+-]?\d+$/.test(value.trim())) throw new Error(`Invalid integer: ${value}`);
  const parsed = Number(value);
  if (!Number.isSafeInteger(parsed)) throw new Error(`Integer outside the exact JavaScript range: ${value}`);
  return parsed;
}
