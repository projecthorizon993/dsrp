// Production-evidence validation for catalog switches.
//
// A catalog entry is not evidence. The compiler cannot see a preference that is read nowhere,
// so this module checks the claim against the tree: the production references, the tests that
// exercise them, and the persistence plumbing for every option.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const SKIP_TEST_FILES = /_tests\.rs$/;
const TRUTHY = new Set(['true', '1', 'yes']);

/// Reads a Rust file into lines, their code-only form (comments, strings and char literals
/// blanked out so their braces never count), and the line ranges of every test module.
export { readSource };
function readSource(root, file) {
	const lines = readFileSync(join(root, file), 'utf8').split('\n');
	const code = lines.map(() => '');
	let mode = 'code';
	let rawHashes = 0;
	let blockDepth = 0;
	for (let index = 0; index < lines.length; index += 1) {
		const line = lines[index];
		let out = '';
		let position = 0;
		while (position < line.length) {
			const two = line.slice(position, position + 2);
			if (mode === 'line') {
				mode = 'code';
				break;
			}
			if (mode === 'block') {
				if (two === '*/') {
					blockDepth -= 1;
					position += 2;
					if (blockDepth === 0) mode = 'code';
					continue;
				}
				if (two === '/*') {
					blockDepth += 1;
					position += 2;
					continue;
				}
				position += 1;
				continue;
			}
			if (mode === 'string') {
				if (line[position] === '\\') {
					position += 2;
					continue;
				}
				if (line[position] === '"') mode = 'code';
				position += 1;
				continue;
			}
			if (mode === 'char') {
				if (line[position] === '\\') {
					position += 2;
					continue;
				}
				if (line[position] === '\'') mode = 'code';
				position += 1;
				continue;
			}
			if (mode === 'raw') {
				const end = line.indexOf('"'.padEnd(rawHashes + 1, '#'), position);
				if (end < 0) {
					position = line.length;
					continue;
				}
				mode = 'code';
				position = end + rawHashes + 1;
				continue;
			}
			if (two === '//') {
				mode = 'line';
				position = line.length;
				continue;
			}
			if (two === '/*') {
				mode = 'block';
				blockDepth = 1;
				position += 2;
				continue;
			}
			if (line[position] === '"') {
				mode = 'string';
				position += 1;
				continue;
			}
			if (line[position] === '\'') {
				// A lifetime (`'a`, `'static`) is not a char literal; treating it as one would
				// swallow every brace until the next apostrophe.
				const next = line[position + 1] ?? '';
				if (/[A-Za-z_]/.test(next) && line[position + 2] !== '\'') {
					out += line.slice(position, position + 2);
					position += 2;
					continue;
				}
				mode = 'char';
				position += 1;
				continue;
			}
			const raw = /^r(#+)"/.exec(line.slice(position));
			if (raw && !/[A-Za-z_]/.test(line[position - 1] ?? ' ')) {
				mode = 'raw';
				rawHashes = raw[1].length;
				position += raw[0].length;
				continue;
			}
			out += line[position];
			position += 1;
		}
		code[index] = out;
		if (mode === 'line') mode = 'code';
	}
	const ranges = [];
	if (!SKIP_TEST_FILES.test(file)) {
		const endOfBlock = (start) => {
			let depth = 0;
			let started = false;
			for (let index = start; index < lines.length; index += 1) {
				for (const char of code[index]) {
					if (char === '{') {
						depth += 1;
						started = true;
					} else if (char === '}') {
						depth -= 1;
						if (started && depth === 0) return index;
					}
				}
			}
			return lines.length - 1;
		};
		for (let index = 0; index < lines.length; index += 1) {
			if (code[index].trim() !== '#[cfg(test)]') continue;
			let next = index + 1;
			while (next < lines.length && lines[next].trim() === '') next += 1;
			if (next >= lines.length || !lines[next].trim().startsWith('mod')) continue;
			let end = next;
			for (let scan = next; scan < lines.length; scan += 1) {
				if (code[scan].includes('{')) {
					end = endOfBlock(scan);
					break;
				}
				if (code[scan].includes(';')) {
					end = scan;
					break;
				}
			}
			ranges.push([index, end]);
			index = end;
		}
		// A `#[test]` function is test code wherever it sits: this file keeps some of them in a
		// demo-only impl, so the cfg(test) module ranges alone would leave them standing as if
		// they were production evidence.
		const inRange = (line) => ranges.some(([start, end]) => line >= start && line <= end);
		for (let index = 0; index < lines.length; index += 1) {
			if (!/^#\[test/.test(code[index].trim())) continue;
			let body = index;
			for (let scan = index; scan < lines.length; scan += 1) {
				if (code[scan].includes('{')) {
					body = endOfBlock(scan);
					break;
				}
				if (code[scan].includes(';')) {
					body = scan;
					break;
				}
			}
			for (let line = index; line <= body; line += 1) {
				if (!inRange(line)) ranges.push([line, line]);
			}
			index = body;
		}
	}
	return { lines, code, ranges };
}

/// Strip Rust test modules, leaving the production source.
///
/// Stopping at the first `#[cfg(test)]` is wrong here: `lib.rs` declares several test modules
/// near the top, before production code. This removes each cfg(test) module declaration or block
/// and keeps everything else.
///
/// Brace counting has to ignore comments, string and char literals: a test body full of
/// `format!("{name}")` braces would otherwise close its module early and leave test-only symbols
/// standing as if they were production evidence.
export function productionSource(root, file) {
	if (SKIP_TEST_FILES.test(file)) return '';
	const { lines, code, ranges } = readSource(root, file);
	const skip = new Array(lines.length).fill(false);
	for (const [start, end] of ranges) {
		for (let line = start; line <= end; line += 1) skip[line] = true;
	}
	return lines.filter((_, line) => !skip[line]).join('\n');
}

/// Per-line ownership map used to name the sink that reads a symbol.
///
/// `symbol` is the nearest enclosing `fn` name, so a manifest entry can name a function instead
/// of a field. `inTest` marks lines inside a cfg(test) module or a dedicated test file.
export function lineIndex(root, file) {
	const raw = readFileSync(join(root, file), 'utf8').split('\n');
	if (SKIP_TEST_FILES.test(file)) {
		// A dedicated test file is test code end to end: name the nearest preceding test fn.
		const symbol = new Array(raw.length).fill('');
		let current = '';
		for (let index = 0; index < raw.length; index += 1) {
			const declaration = raw[index]
				.trim()
				.match(/^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+([a-z_][a-z0-9_]*)\s*[<(]/);
			if (declaration) current = declaration[1];
			symbol[index] = current;
		}
		return raw.map((_, index) => ({ symbol: symbol[index], inTest: true }));
	}
	const { lines, ranges } = readSource(root, file);
	const inTest = lines.map((_, index) => ranges.some(([start, end]) => index >= start && index <= end));
	const symbol = new Array(lines.length).fill('');
	let current = '';
	let pending = '';
	const stack = [];
	let depth = 0;
	for (let index = 0; index < lines.length; index += 1) {
		const line = lines[index];
		const declaration = line
			.trim()
			.match(/^(?:pub(?:\([^)]*\))?\s+)?(?:const\s+|async\s+|unsafe\s+|extern\s+"?[A-Za-z]+"?\s+)*(?:const\s+)?fn\s+([a-z_][a-z0-9_]*)\s*[<(]/);
		if (declaration) pending = declaration[1];
		let opens = 0;
		let closes = 0;
		for (const char of line) {
			if (char === '{') opens += 1;
			else if (char === '}') closes += 1;
		}
		if (opens > 0 && pending) {
			stack.push(current);
			current = pending;
			pending = '';
		}
		symbol[index] = current;
		depth += opens - closes;
		if (depth < 0) depth = 0;
		if (depth === 0) {
			current = stack.pop() ?? '';
		}
	}
	return lines.map((_, index) => ({ symbol: symbol[index], inTest: inTest[index] }));
}

function escapedSymbol(symbol) {
	return symbol.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function hasSymbol(source, symbol) {
	return new RegExp(`\\b${escapedSymbol(symbol)}\\b`).test(source);
}

function readManifest(root) {
	const path = join(root, 'tools/mod-port/evidence-map.json');
	let parsed;
	try {
		parsed = JSON.parse(readFileSync(path, 'utf8'));
	} catch (error) {
		throw new Error(`could not read ${path}: ${error.message}`);
	}
	if (!parsed || typeof parsed !== 'object' || typeof parsed.entries !== 'object') {
		throw new Error(`evidence manifest ${path} has no entries object`);
	}
	return parsed.entries;
}

function checkReference(root, pluginId, kind, reference, failures) {
	if (!reference || typeof reference.file !== 'string' || typeof reference.symbol !== 'string') {
		failures.push(`${pluginId}: ${kind} reference must name file and symbol`);
		return;
	}
	let source;
	try {
		source = kind === 'production' ? productionSource(root, reference.file) : readFileSync(join(root, reference.file), 'utf8');
	} catch {
		failures.push(`${pluginId}: ${kind} file ${reference.file} is missing`);
		return;
	}
	if (!hasSymbol(source, reference.symbol)) {
		failures.push(`${pluginId}: ${kind} symbol ${reference.symbol} is absent from ${reference.file}`);
		return;
	}
	// A symbol that exists but is never reached is not evidence. This is what let a preference
	// plus an orphan helper pass as a production sink: the function existed in the stripped
	// source, so `hasSymbol` was happy, and nothing ever called it. A function must have a call
	// site; a field or enum variant only has to be read or constructed somewhere.
	if (kind === 'production' && !isUsed(root, source, reference.symbol)) {
		failures.push(`${pluginId}: production symbol ${reference.symbol} is never called from ${reference.file} or any other production file`);
	}
}

/// Every Rust file under the workspace, minus vendored and build output directories.
///
/// The call-site check has to look beyond the file that defines a symbol: a wrapper in one
/// module is usually where the real call lives.
function listProductionFiles(root) {
	const found = [];
	const walk = (directory) => {
		let entries;
		try {
			entries = readdirSync(directory, { withFileTypes: true });
		} catch {
			return;
		}
		for (const entry of entries) {
			const path = join(directory, entry.name);
			if (entry.isDirectory()) {
				if (entry.name === 'vendor' || entry.name === 'target' || entry.name === 'node_modules') continue;
				walk(path);
			} else if (entry.name.endsWith('.rs')) {
				found.push(path.slice(root.length + 1).split('\\').join('/'));
			}
		}
	};
	walk(root);
	return found;
}

/// Whether `symbol` is reached from production code.
///
/// Functions need a call site; anything else (a preference field, an enum variant) only has to
/// be read or constructed, because that is what "reached" means for data. Neither its own
/// declaration nor test code counts.
function isUsed(root, definingSource, symbol) {
	const declaration = new RegExp(`\\b(fn|struct|enum|const|static|type)\\s+${symbol}\\b|\\b${symbol}\\s*:`);
	const mention = new RegExp(`(^|[^A-Za-z0-9_])${symbol}\\b`);
	const searching = (line) => {
		if (line.trim().startsWith('///') || line.trim().startsWith('//')) return false;
		if (declaration.test(line)) return false;
		return mention.test(line);
	};
	for (const line of definingSource.split('\n')) {
		if (searching(line)) return true;
	}
	for (const file of listProductionFiles(root)) {
		let source;
		try {
			source = productionSource(root, file);
		} catch {
			continue;
		}
		for (const line of source.split('\n')) {
			if (searching(line)) return true;
		}
	}
	return false;
}

function checkOption(root, pluginId, option, failures) {
	const field = option.field ?? option;
	if (typeof field !== 'string' || field.length === 0) {
		failures.push(`${pluginId}: option must name a preference field`);
		return;
	}
	let preferences = '';
	let ui = '';
	let settings = '';
	let appSettings = '';
	try {
		preferences = readFileSync(join(root, 'crates/local-store/src/lib.rs'), 'utf8');
		ui = readFileSync(join(root, 'crates/ui/src/lib.rs'), 'utf8');
		settings = readFileSync(join(root, 'crates/ui/src/settings.rs'), 'utf8');
		appSettings = readFileSync(join(root, 'apps/desktop/src/app_settings.rs'), 'utf8');
	} catch (error) {
		failures.push(`${pluginId}: option ${field} plumbing file is missing: ${error.message}`);
		return;
	}
	if (!new RegExp(`\\b${field}\\s*:`).test(preferences)) failures.push(`${pluginId}: option ${field} has no AppPreferences field`);
	if (!new RegExp(`\\b${field}\\s*:`).test(ui)) failures.push(`${pluginId}: option ${field} has no MessagingUi field`);
	if (!new RegExp(`\\b${field}\\s*:\\s*ui\\.${field}\\b`).test(appSettings)) failures.push(`${pluginId}: option ${field} is not observed from the UI`);
	if (!new RegExp(`ui\\.${field}\\s*=\\s*value\\.${field}\\b`).test(appSettings)) failures.push(`${pluginId}: option ${field} is not restored from preferences`);
	if (option.switch !== false && !new RegExp(`&mut self\\.${field}\\b`).test(settings)) {
		failures.push(`${pluginId}: option ${field} has no editing control in the built-in mods page`);
	}
}

/// Validate every implemented switch against the manifest. Returns failures and notes.
export function validateEvidence(root, plugins) {
	const entries = readManifest(root);
	const failures = [];
	const notes = [];
	const implemented = plugins.filter((plugin) => plugin.setting && plugin.port !== 'Planned' && plugin.port !== 'Unsupported');
	for (const plugin of implemented) {
		const evidence = entries[plugin.id];
		if (!evidence) {
			failures.push(`${plugin.id}: ${plugin.port} has no production-evidence manifest entry`);
			continue;
		}
		if (evidence.setting && evidence.setting !== plugin.setting) {
			failures.push(`${plugin.id}: evidence names Setting::${evidence.setting}, catalog declares Setting::${plugin.setting}`);
		}
		const production = Array.isArray(evidence.production) ? evidence.production : [];
		const tests = Array.isArray(evidence.tests) ? evidence.tests : [];
		if (production.length === 0) failures.push(`${plugin.id}: evidence lists no production sink`);
		if (tests.length === 0) failures.push(`${plugin.id}: evidence lists no enabled/disabled test`);
		for (const reference of production) checkReference(root, plugin.id, 'production', reference, failures);
		for (const reference of tests) checkReference(root, plugin.id, 'test', reference, failures);
		for (const option of evidence.options ?? []) checkOption(root, plugin.id, option, failures);
	}
	for (const id of Object.keys(entries)) {
		if (!plugins.some((plugin) => plugin.id === id)) {
			failures.push(`${id}: evidence manifest entry has no catalog plugin`);
		}
	}
	const claimed = implemented.filter((plugin) => entries[plugin.id]).length;
	notes.push(`${claimed}/${implemented.length} implemented switches have production evidence`);
	return { failures, notes };
}

/// Whether an evidence-manifest value explicitly permits a step. Kept tiny and explicit.
export function allow(value) {
	return typeof value === 'string' && TRUTHY.has(value.trim().toLowerCase());
}