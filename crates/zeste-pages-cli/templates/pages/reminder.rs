// A page set says, as a resource does (the book, "Page sets"):
// #[rule(authenticated, actions(list, detail))]  who reads which page
// #[search(Book::title(), unaccent)]             ?search=
// #[ordering(by(title, year), default("title"))] ?ordering=
// #[pages(.., lookup = slug)]                    /books/{slug}, not /books/{id}
// #[pages(.., filters = BookFilters)]            a filterset of the API's
// #[pages(.., own_pages)] and #[own_pages] impl  pages of its own
