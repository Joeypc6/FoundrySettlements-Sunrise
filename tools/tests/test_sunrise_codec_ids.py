"""Check active codec IDs, not legacy field names or full payload shapes.

Legacy conditions/functions arrays are ignored by the pinned decoder and are a
separate content migration risk. Table context IDs are advisory in Sunrise:
unknown contexts fall back to generic, but are flagged here as probable typos.
"""
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[2]
MANIFEST = json.loads((Path(__file__).with_name('sunrise_codec_ids.json')).read_text())


def validate(document, domain):
    errors = []

    def check(value, context, path):
        normalized = value if isinstance(value, str) and ':' in value else 'minecraft:' + value if isinstance(value, str) else value
        if normalized not in MANIFEST[context] and normalized not in MANIFEST['foundry'].get(context, []):
            errors.append(f'{path}: unknown {context} codec {value!r}')

    def typed(node, context, path):
        if isinstance(node, list):
            for i, child in enumerate(node):
                typed(child, context, f'{path}[{i}]')
            return
        if not isinstance(node, dict):
            return
        check(node.get('type'), context, f'{path}.type')
        kind = node.get('type', '').removeprefix('minecraft:') if isinstance(node.get('type'), str) else ''
        if context == 'condition':
            if kind == 'inverted' and 'term' in node:
                typed(node['term'], 'condition', f'{path}.term')
            if kind in ('any_of', 'all_of') and 'terms' in node:
                typed(node['terms'], 'condition', f'{path}.terms')
        else:
            if node.get('condition') is not None:
                typed(node['condition'], 'condition', f'{path}.condition')
            for key in ({'sequence': ('functions',), 'filtered': ('on_pass', 'on_fail'), 'modify_contents': ('modifier',)}.get(kind, ())):
                if key in node:
                    typed(node[key], 'function', f'{path}.{key}')
            if kind == 'set_contents':
                for i, child in enumerate(node.get('entries', [])):
                    entry(child, f'{path}.entries[{i}]')

    def fields(node, path):
        if not isinstance(node, dict):
            return
        for key, context in (('condition', 'condition'), ('modifier', 'function')):
            if node.get(key) is not None:
                typed(node[key], context, f'{path}.{key}')

    def entry(node, path):
        if not isinstance(node, dict):
            return
        check(node.get('type'), 'entry', f'{path}.type')
        fields(node, path)
        for i, child in enumerate(node.get('children', [])):
            entry(child, f'{path}.children[{i}]')
        if node.get('type') in ('loot_table', 'minecraft:loot_table') and isinstance(node.get('value'), dict):
            table(node['value'], f'{path}.value')

    def table(node, path):
        if not isinstance(node, dict):
            return
        if node.get('type') is not None:
            check(node['type'], 'table', f'{path}.type')
        fields(node, path)
        for i, pool in enumerate(node.get('pools', [])):
            p = f'{path}.pools[{i}]'
            fields(pool, p)
            for j, child in enumerate(pool.get('entries', [])):
                entry(child, f'{p}.entries[{j}]')

    if domain == 'loot_table':
        table(document, '$')
    else:
        check(document.get('type'), 'recipe', '$.type')
    return errors


class CodecIds(unittest.TestCase):
    def test_active_condition_and_unrelated_item_data(self):
        table = {'pools': [{'entries': [{'type': 'minecraft:item', 'name': 'minecraft:stone',
                 'condition': {'type': 'minecraft:block_state_property'},
                 'components': {'type': 'not:a_loot_codec'}}]}]}
        self.assertEqual(validate(table, 'loot_table'), ["$.pools[0].entries[0].condition.type: unknown condition codec 'minecraft:block_state_property'"])
        table['pools'][0]['entries'][0]['condition']['type'] = 'minecraft:match_block'
        self.assertEqual(validate(table, 'loot_table'), [])

    def test_nested_codecs_and_recipe(self):
        table = {'pools': [{'entries': [{'type': 'minecraft:group', 'children': [
            {'type': 'minecraft:item', 'modifier': {'type': 'minecraft:filtered',
             'on_pass': {'type': 'minecraft:unknown'}, 'on_fail': {'type': 'minecraft:discard'}}}]}]}]}
        self.assertEqual(validate(table, 'loot_table'), [
            "$.pools[0].entries[0].children[0].modifier.on_pass.type: unknown function codec 'minecraft:unknown'"])
        self.assertEqual(validate({'type': 'minecraft:not_a_recipe'}, 'recipe'),
                         ["$.type: unknown recipe codec 'minecraft:not_a_recipe'"])

    def test_shipped_data(self):
        failures = []
        counts = {'loot_table': 0, 'recipe': 0}
        for namespace in (ROOT / 'data').iterdir():
            for domain in counts:
                for path in sorted((namespace / domain).rglob('*.json')):
                    counts[domain] += 1
                    for error in validate(json.loads(path.read_text(encoding='utf-8')), domain):
                        failures.append(f'{path.relative_to(ROOT).as_posix()}: {error}')
        self.assertTrue(all(counts.values()), f'No data scanned: {counts}')
        self.assertEqual(failures, [], '\n' + '\n'.join(failures))


if __name__ == '__main__':
    unittest.main()
