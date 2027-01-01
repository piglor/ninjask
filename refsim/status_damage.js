#!/usr/bin/env node
/**
 * Battles of the pinned Showdown in which a Pokémon has a status that a weather or a terrain would prevent, and the damage
 * Showdown deals in them: what the damage numbers of an observation (src/damage_rows.rs) must be.
 *
 *   node refsim/status_damage.js <formatid> '<JSON of a typical set>' > cases.jsonl
 *
 * Every Pokémon of the format with an ability that sets a weather or a terrain when it comes in (read from the handlers, no
 * list of names), Mega formes included, stands with every status opposite a plain Pokémon and opposite one with Leaf Guard,
 * and has the status itself. It comes in, or evolves, before the status or after it, for either player, and what it set
 * lasts or is over. A status is given with no weather and no terrain up, as a game gives it before or after them. At the end
 * the Pokémon that set the field still has its ability, or Gastro Acid has suppressed it, or Entrainment has replaced it.
 *
 * All sets are the typical one, so the numbers each player can work out are the true ones. One line a case: for each player
 * the team and what it is sent (log lines and requests), and for the first Pokémon of each side the 16 rolls of its moves
 * on the other's (`evolving`: when it Mega Evolves this turn, the field staying as it is).
 */
'use strict';

const path = require('path');
const PS = require('./showdown_path').showdownPath();
const { Dex, Battle, toID } = require(path.join(PS, 'dist', 'sim'));
const { extractChannelMessages } = require(path.join(PS, 'dist', 'sim', 'battle'));
const { resolveFormat } = require('./showdown_path');

const [formatId, typicalText] = process.argv.slice(2);
const typical = JSON.parse(typicalText);
const format = resolveFormat(PS, formatId).format;
const dex = Dex.forFormat(format);
const legal = JSON.parse(require('fs').readFileSync(0, 'utf8'));

const MOVES = ['Body Slam', 'Surf', 'Flamethrower', 'Thunderbolt'];
const STATUSES = ['brn', 'par', 'psn', 'tox', 'slp', 'frz'];
const PLAIN = 'Snorlax';
const PARTNER = 'Milotic';
const FILLERS = ['Garchomp', 'Kingambit'];

/** The ability the numbers assume: the first by id. */
const first = species => Object.values(species.abilities).map(toID).sort()[0];
const sets = ability => /set(Weather|Terrain)\(/.test(String(dex.abilities.get(ability).onStart));

function pack(name, ability, item = '') {
	const points = typical.stat_points.join(',');
	return `${name}||${item}|${toID(ability)}|${MOVES.map(m => m.replace(/ /g, '')).join(',')}|${typical.nature}|${points}||||50|`;
}

/** The Pokémon that set a field, each by what it is before it does. */
function setters() {
	const out = [];
	for (const name of legal) {
		const species = dex.species.get(name);
		if (!species.exists || species.battleOnly && !species.isMega) continue;
		for (const ability of Object.values(species.abilities).filter(sets)) {
			if (species.isMega) {
				const base = dex.species.get(species.baseSpecies);
				out.push({ name: species.name, base: base.name, ability: first(base), item: species.requiredItem, mega: true });
			} else {
				out.push({ name: `${species.name} (${ability})`, base: species.name, ability: toID(ability), item: '', mega: false });
			}
		}
	}
	return out;
}

const fieldOf = b => ({ weather: b.field.weather, terrain: b.field.terrain });
function setField(b, { weather, terrain }, source) {
	b.field.clearWeather();
	b.field.clearTerrain();
	if (weather) b.field.setWeather(weather, source);
	if (terrain) b.field.setTerrain(terrain, source);
}

function evolve(b, pokemon) {
	const before = pokemon.species.name;
	b.actions.runMegaEvo(pokemon);
	if (pokemon.species.name === before) throw new Error(`${before} did not Mega Evolve`);
}

/** The 16 rolls of `move`, used by the first Pokémon of `side` on the other's, in the battle saved as `json`. */
function rolls(json, side, move, evolving) {
	const b = Battle.fromJSON(json);
	const [user, target] = [b.sides[side].active[0], b.sides[1 - side].active[0]];
	if (evolving) {
		const field = fieldOf(b);
		evolve(b, user);
		setField(b, field, user);
	}
	let roll = 0;
	b.prng = {
		random: (m, n) => m === 16 && n === undefined ? roll : n === undefined ? 0 : m,
		randomChance: () => false,
		sample: list => list[0],
		shuffle: () => {},
		getSeed: () => '',
	};
	let out = null;
	b.actions.hitStepAccuracy = targets => targets.map(() => true);
	// Nothing is dealt: the hit loop is told that nobody was hit, which ends it.
	b.actions.getSpreadDamage = (damage, targets, source, active) => {
		if (targets.includes(target)) {
			b.activeTarget = target;
			active.willCrit = false;
			out = [];
			for (roll = 0; roll < 16; roll++) {
				const dealt = b.actions.getDamage(source, target, active, true);
				out.push(typeof dealt === 'number' ? dealt : 0);
			}
		}
		return targets.map(() => false);
	};
	b.actions.useMoveInner(toID(move), user, { target });
	// A step before the damage (an immunity) took the target out.
	return out || Array(16).fill(0);
}

function play(c) {
	const b = new Battle({ formatid: format.id, seed: [1, 2, 3, 4] });
	const setter = pack(c.setter.base, c.setter.ability, c.setter.item);
	const late = c.order === 'status first' && !c.setter.mega && !c.self;
	const foe = dex.species.get(c.self ? PLAIN : c.victim);
	const mine = late ? [pack(FILLERS[0], first(dex.species.get(FILLERS[0]))), setter] : [setter, pack(FILLERS[0], first(dex.species.get(FILLERS[0])))];
	const partner = pack(PARTNER, first(dex.species.get(PARTNER)));
	const filler = pack(FILLERS[1], first(dex.species.get(FILLERS[1])));
	const teams = [[mine[0], partner, mine[1], filler], [pack(foe.name, first(foe)), partner, pack(FILLERS[0], first(dex.species.get(FILLERS[0]))), filler]];
	if (c.side === 1) teams.reverse();
	const events = [[], []];
	let read = 0;
	const flush = () => {
		const lines = extractChannelMessages(b.log.slice(read).join('\n'), [1, 2]);
		read = b.log.length;
		for (const s of [0, 1]) events[s].push({ lines: lines[s + 1], request: JSON.stringify(b.sides[s].activeRequest) });
	};
	b.setPlayer('p1', { name: 'One', team: teams[0].join(']') });
	b.setPlayer('p2', { name: 'Two', team: teams[1].join(']') });
	flush();
	b.choose('p1', 'team 1234');
	b.choose('p2', 'team 1234');
	flush();

	const own = b.sides[c.side];
	const who = own.pokemon.find(p => p.species.name === c.setter.base);
	const ill = c.self ? who : b.sides[1 - c.side].active[0];
	const enter = () => {
		if (late) b.actions.switchIn(who, 0, null, true);
		if (c.setter.mega && c.order !== 'not evolved') evolve(b, who);
	};
	const sicken = () => {
		const field = fieldOf(b);
		b.field.clearWeather();
		b.field.clearTerrain();
		ill.setStatus(c.status, null, null, true);
		if (ill.status !== c.status) throw new Error(`${JSON.stringify(c)}: Showdown refuses the status without a field`);
		setField(b, field, who);
	};
	if (c.order === 'setter first') {
		enter();
		sicken();
	} else {
		sicken();
		enter();
	}
	if (!b.field.weather && !b.field.terrain && c.order !== 'not evolved') throw new Error(`${JSON.stringify(c)}: nothing was set`);
	if (c.field === 'over') setField(b, {}, who);
	if (c.ability !== 'kept') {
		const field = fieldOf(b);
		const done = c.ability === 'suppressed' ? who.addVolatile('gastroacid') :
			who.setAbility('pressure', null, dex.moves.get('entrainment'));
		if (!done) throw new Error(`${JSON.stringify(c)}: Showdown refuses the change of the ability`);
		if (JSON.stringify(fieldOf(b)) !== JSON.stringify(field)) throw new Error(`${JSON.stringify(c)}: the field went with the ability`);
	}
	for (const side of b.sides) {
		const [user, target] = [side.active[0], side.foe.active[0]];
		for (const move of MOVES) b.add('move', user, move, target);
	}
	b.makeRequest('move');
	flush();

	const json = JSON.stringify(b.toJSON());
	const truth = [0, 1].map(s => {
		const out = { hp: b.sides[s].active[0].hp, rolls: MOVES.map(m => rolls(json, s, m, false)) };
		if (c.order === 'not evolved' && s === c.side) out.evolving = MOVES.map(m => rolls(json, s, m, true));
		return out;
	});
	return { ...c, setter: c.setter.name, teams: teams.map(t => t.join(']')), events, truth };
}

const leafGuard = legal.map(n => dex.species.get(n)).find(s => !s.isMega && !s.battleOnly && first(s) === 'leafguard');
if (!leafGuard) throw new Error('no Pokémon of the format is taken to have Leaf Guard');
for (const setter of setters()) {
	for (const status of STATUSES) {
		for (const side of [0, 1]) {
			const ways = [['setter first', 'lasts'], ['setter first', 'over'], ['status first', 'lasts'], ['status first', 'over']];
			if (setter.mega) ways.push(['not evolved', 'over']);
			for (const victim of [PLAIN, leafGuard.name, null]) {
				for (const [order, field] of ways) {
					const self = victim === null;
					// Only an evolution can come after the Pokémon's own status.
					if (self && order === 'status first' && !setter.mega) continue;
					for (const ability of ['kept', 'suppressed', 'replaced']) {
						console.log(JSON.stringify(play({ setter, status, side, victim: victim || setter.name, self, order, field, ability })));
					}
				}
			}
		}
	}
}
