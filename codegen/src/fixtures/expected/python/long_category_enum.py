


class TestCategory(Enum):
    """Enumerated source categories.

    A source-defined category with an intentionally long description that must wrap before the
    generated Python line exceeds the configured limit.

    Attributes:
        A_LONG_MEMBER_NAME: An intentionally long member description that must wrap without losing
            any of its source-defined words or punctuation.

    """

    A_LONG_MEMBER_NAME = "first"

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
    "a_long_member_name": TestCategory.A_LONG_MEMBER_NAME,
}
