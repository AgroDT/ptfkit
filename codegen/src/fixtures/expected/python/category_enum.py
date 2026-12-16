


class TestCategory(Enum):
    """Test category type.

    Attributes:
        FIRST: First test category.

    """

    FIRST = "first"

    @classmethod
    def array(cls, values: Iterable[TestCategory]) -> EnumArray[TestCategory]:
        """Encode members once as a reusable typed enum array."""
        return EnumArray._from_members(cls, values)  # noqa: SLF001

    @classmethod
    def from_string(cls, value: str) -> TestCategory:
        """Parse an exact, case-sensitive YAML name or raise EnumParseError."""
        member = _TEST_CATEGORY_BY_NAME.get(value)
        if member is not None:
            return member
        raise EnumParseError(cls, value)


_TEST_CATEGORY_BY_NAME = {
    "first": TestCategory.FIRST,
}
