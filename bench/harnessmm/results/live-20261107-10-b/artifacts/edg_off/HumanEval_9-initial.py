def rolling_max(numbers: List[int]) -> List[int]:
    if not numbers:
        return []
    current_max = numbers[0]
    result = [current_max]
    for num in numbers[1:]:
        current_max = max(current_max, num)
        result.append(current_max)
    return result