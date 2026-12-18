'use strict';
// The flags an ability's `onModifyMove` source assigns that the export probe (`modifyMoveFlags` in export_format.js)
// did not see, read from the source text: fail closed. Returns the unseen flag names, plus `*` for any form whose
// names cannot be read from the text: a computed key (`flags[k] = 1`, a template key), a compound assignment
// (`flags ||= {}`), `move["flags"]`, `move.flags = {...}`, `Object.assign(move.flags, ...)` and a spread of `move.flags`.
const OP = '(?:\\|\\||&&|\\?\\?)?';

function unseenMoveFlags(src, seen) {
	const names = new Set();
	for (const m of src.matchAll(new RegExp(`flags\\.(\\w+)\\s*${OP}=(?!=)`, 'g'))) names.add(m[1]);
	for (const m of src.matchAll(new RegExp(`flags\\[\\s*(['"])(\\w+)\\1\\s*\\]\\s*${OP}=(?!=)`, 'g'))) names.add(m[2]);
	const out = [...names].filter(n => !seen.includes(n));
	const opaque = [
		new RegExp(`flags\\[(?!\\s*(['"])\\w+\\1\\s*\\])[^\\]]*\\]\\s*${OP}=(?!=)`),
		/flags\s*(?:\|\||&&|\?\?)=/,
		/\[\s*['"`]flags['"`]\s*\]/,
		/\.flags\s*=(?!=)|Object\.assign\(\s*[\w.]*flags\b|\.\.\.\s*[\w.]*flags\b/,
	];
	if (opaque.some(re => re.test(src))) out.push('*');
	return out.sort();
}

module.exports = { unseenMoveFlags };
