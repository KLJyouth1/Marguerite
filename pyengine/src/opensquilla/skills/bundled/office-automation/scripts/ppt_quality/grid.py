from __future__ import annotations

from dataclasses import dataclass

POINT_EMU = 12_700


@dataclass(frozen=True)
class Grid:
    width: int = 12_192_000
    height: int = 6_858_000
    margin: int = 457_200
    baseline: int = 127_000
    columns: int = 12
    gutter: int = 127_000

    def snap(self, value: int | float) -> int:
        return int((int(value) + POINT_EMU // 2) // POINT_EMU * POINT_EMU)

    def snap_vertical(self, value: int | float) -> int:
        return int((int(value) + self.baseline // 2) // self.baseline * self.baseline)

    @property
    def content_width(self) -> int:
        return self.width - 2 * self.margin

    @property
    def content_height(self) -> int:
        return self.height - 2 * self.margin

    @property
    def column_width(self) -> int:
        return (self.content_width - (self.columns - 1) * self.gutter) // self.columns

    def column(self, index: int) -> int:
        if not 0 <= index < self.columns:
            raise IndexError(f"column {index} outside 0..{self.columns - 1}")
        return self.margin + index * (self.column_width + self.gutter)

    def span(self, start: int, count: int) -> int:
        if start < 0 or count < 1 or start + count > self.columns:
            raise ValueError(f"invalid grid span {start}+{count}")
        return count * self.column_width + (count - 1) * self.gutter

    def box(self, x: int, y: int, width: int, height: int) -> tuple[int, int, int, int]:
        return self.column(x), self.snap_vertical(y), self.span(0, width), self.snap(height)
