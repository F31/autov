use autov_contracts::error::{CoreError, CoreResult, ErrorCode};
use autov_contracts::ports::{Repositories, UnitOfWork};

/// Small helper that lets a use case return an owned value from an
/// object-safe UoW closure. The closure is invoked exactly once inside the
/// transaction.
pub fn within_transaction<T>(
    uow: &mut dyn UnitOfWork,
    operation: impl FnOnce(&mut dyn Repositories) -> CoreResult<T>,
) -> CoreResult<T> {
    let mut operation = Some(operation);
    let mut result = None;
    uow.transaction(&mut |repositories| {
        let operation = operation.take().ok_or_else(|| {
            CoreError::new(
                ErrorCode::Internal,
                "unit-of-work closure attempted to execute more than once",
            )
        })?;
        result = Some(operation(repositories)?);
        Ok(())
    })?;
    result.ok_or_else(|| {
        CoreError::new(
            ErrorCode::Internal,
            "unit-of-work completed without producing a result",
        )
    })
}
