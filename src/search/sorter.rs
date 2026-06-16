use super::ast::{SortField, SortOrder, SortSpec};
use super::evaluator::{primary_name, usage_name};
use super::index::SearchRecord;
use std::cmp::Ordering;

pub(crate) fn compare_records(
    lhs: &SearchRecord,
    lhs_path: &str,
    rhs: &SearchRecord,
    rhs_path: &str,
    sort: &[SortSpec],
) -> Ordering {
    let specs;
    let sort = if sort.is_empty() {
        specs = [SortSpec {
            field: SortField::Score,
            order: SortOrder::Desc,
        }];
        &specs[..]
    } else {
        sort
    };

    for spec in sort {
        let ordering = compare_by_field(lhs, lhs_path, rhs, rhs_path, spec.field);
        let ordering = match spec.order {
            SortOrder::Asc => ordering,
            SortOrder::Desc => ordering.reverse(),
        };
        if ordering != Ordering::Equal {
            return ordering;
        }
    }

    lhs_path.cmp(rhs_path)
}

fn compare_by_field(
    lhs: &SearchRecord,
    lhs_path: &str,
    rhs: &SearchRecord,
    rhs_path: &str,
    field: SortField,
) -> Ordering {
    match field {
        SortField::Name => lhs.name.cmp(&rhs.name),
        SortField::Path => lhs_path.cmp(rhs_path),
        SortField::Size => lhs.size.cmp(&rhs.size),
        SortField::Created => lhs.created_time.cmp(&rhs.created_time),
        SortField::Modified => lhs.modified_time.cmp(&rhs.modified_time),
        SortField::Accessed => lhs.accessed_time.cmp(&rhs.accessed_time),
        SortField::Extension => lhs.extension.cmp(&rhs.extension),
        SortField::Category => lhs
            .primary
            .map(primary_name)
            .unwrap_or_default()
            .cmp(rhs.primary.map(primary_name).unwrap_or_default()),
        SortField::Usage => lhs
            .usage
            .map(usage_name)
            .unwrap_or_default()
            .cmp(rhs.usage.map(usage_name).unwrap_or_default()),
        SortField::Depth => lhs.depth.cmp(&rhs.depth),
        SortField::Score => rhs
            .is_dir
            .cmp(&lhs.is_dir)
            .then_with(|| rhs.size.cmp(&lhs.size)),
    }
}
