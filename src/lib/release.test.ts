import { describe, expect, it } from 'vitest';
import pkg from '../../package.json';
import tauriConf from '../../src-tauri/tauri.conf.json';
import cargoToml from '../../src-tauri/Cargo.toml?raw';

/** A release has one version; the three manifests must never drift apart. */
describe('release metadata', () => {
  const cargoVersion = /^version\s*=\s*"([^"]+)"/m.exec(cargoToml)?.[1];

  it('uses the same version in package.json, tauri.conf.json and Cargo.toml', () => {
    expect(cargoVersion).toBeDefined();
    expect(tauriConf.version).toBe(pkg.version);
    expect(cargoVersion).toBe(pkg.version);
  });

  it('is a plain semver version', () => {
    expect(pkg.version).toMatch(/^\d+\.\d+\.\d+$/);
  });

  it('ships a restrictive content security policy', () => {
    const csp = tauriConf.app.security.csp as Record<string, string>;
    expect(csp['default-src']).toBe("'self'");
    expect(csp['script-src']).not.toMatch(/unsafe-(inline|eval)|\*|https?:/);
    expect(csp['object-src']).toBe("'none'");
  });
});
