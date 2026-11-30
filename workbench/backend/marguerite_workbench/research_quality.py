def screen(rows):
    groups = []
    for number, row in enumerate(rows, 1):
        row['reference_id'] = f'R{number}'
        keys = {row.get('origin_key') or row.get('url') or row['reference_id']}
        if row.get('doi'):
            keys.add('doi:' + row['doi'].casefold())
        members = [row]
        for aliases, others in groups.copy():
            if keys & aliases:
                groups.remove((aliases, others))
                keys.update(aliases)
                members.extend(others)
        groups.append((keys, members))

    for _, members in groups:
        blocked = any({'retracted', 'retraction_notice'} & set(r.get('publication_flags', [])) for r in members)
        winner = max(members, key=lambda r: (r['source'] == 'kb', r['source'] == 'pubmed', r.get('version') or 0))
        for row in members:
            if blocked:
                decision, reason = 'exclude', '该文献或其关联版本带有撤稿标记。'
            elif row is not winner:
                decision, reason = 'duplicate', f"同一来源、版本或 DOI，保留 {winner['reference_id']}。"
            elif row['content_kind'] == 'original_excerpt' and row.get('locator'):
                decision, reason = 'include', '可定位至本次检索的知识库原文片段。'
            else:
                decision, reason = 'lead', '索引、摘要或元数据仅供查找原文。'
            row['quality'] = {'decision': decision, 'reason': reason}
    return [row for row in rows if row['quality']['decision'] == 'include']
