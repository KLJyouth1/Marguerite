from hashlib import sha256


def include_payload(name, data):
    if not name.lower().endswith('.zip'):
        return True
    if name != 'website/assets/ecosystem/local-skill-router.zip':
        return False
    if sha256(data).hexdigest() != '504360af66dae0bb747b32879e9bb49fc116b24732264dace0d4aa91aaad5373':
        raise ValueError('公开技能包与登记摘要不符')
    return True
