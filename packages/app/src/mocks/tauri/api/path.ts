const joinParts = (parts: string[]) =>
  parts
    .filter((part) => part != null && part !== "")
    .join("/")
    .replace(/\/{2,}/g, "/");

export async function appDataDir(): Promise<string> {
  return "/tmp/readwise";
}

export async function appConfigDir(): Promise<string> {
  return "/tmp/readwise/config";
}

export async function resourceDir(): Promise<string> {
  return "/tmp/readwise/resources";
}

export async function tempDir(): Promise<string> {
  return "/tmp";
}

export async function join(...parts: string[]): Promise<string> {
  return joinParts(parts);
}
