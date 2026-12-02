# Import one trained object into a NumPy structured array.
# Pass the output path followed by one package RData file, or archived components in order.
args <- commandArgs(trailingOnly = TRUE)
stopifnot(length(args) >= 2L)
objects <- lapply(args[-1L], function(path) {
    env <- new.env(parent = emptyenv())
    name <- load(path, envir = env)
    stopifnot(length(name) == 1L)
    env[[name]]
})
forests <- if (length(objects) == 1L && !inherits(objects[[1]], "ranger")) objects[[1]] else objects
trees <- sum(vapply(forests, function(m) as.integer(m$num.trees), integer(1)))
roots <- vector("list", trees)
branches <- vector("list", trees)
tree_index <- 0L
next_node <- trees
for (model in forests) {
    forest <- model$forest
    stopifnot(inherits(model, "ranger"), identical(forest$treetype, "Regression"),
              all(forest$is.ordered), model$num.trees == 200L)
    for (tree in seq_len(model$num.trees)) {
        children <- forest$child.nodeIDs[[tree]]
        left <- children[[1L]]
        right <- children[[2L]]
        value <- forest$split.values[[tree]]
        feature <- forest$split.varIDs[[tree]]
        if (!is.null(forest$dependent.varID)) feature <- feature - (feature > forest$dependent.varID)
        leaf <- left == 0L
        stopifnot(all(leaf == (right == 0L)), all(lengths(children) == length(value)))
        sample <- numeric(length(value))
        sample[leaf] <- model$random.node.values[which(leaf), tree]
        stopifnot(all(is.finite(value)), all(is.finite(sample[leaf])),
                  all(feature[!leaf] >= 0L & feature[!leaf] < length(forest$independent.variable.names)),
                  all(left[!leaf] > which(!leaf) - 1L & left[!leaf] < length(value)),
                  all(right[!leaf] > which(!leaf) - 1L & right[!leaf] < length(value)))
        feature[leaf] <- 0L
        left[!leaf] <- next_node + left[!leaf] - 1L
        right[!leaf] <- next_node + right[!leaf] - 1L
        ints <- writeBin(as.integer(rbind(left, right, feature)), raw(), size = 4L, endian = "little")
        vals <- writeBin(as.double(rbind(value, sample)), raw(), size = 8L, endian = "little")
        nodes <- rbind(matrix(ints, nrow = 12L), matrix(vals, nrow = 16L))
        tree_index <- tree_index + 1L
        roots[[tree_index]] <- nodes[, 1L]
        branches[[tree_index]] <- as.vector(nodes[, -1L, drop = FALSE])
        next_node <- next_node + length(value) - 1L
    }
}
dtype <- "[('left', '<u4'), ('right', '<u4'), ('feature', '<u4'), ('value', '<f8'), ('sample', '<f8')]"
header <- sprintf("{'descr': %s, 'fortran_order': False, 'shape': (%d,), }", dtype, next_node)
header <- paste0(header, strrep(" ", (-(11L + nchar(header))) %% 64L), "\n")
out <- file(args[1L], "wb")
writeBin(c(as.raw(0x93), charToRaw("NUMPY"), as.raw(c(1L, 0L))), out)
writeBin(nchar(header), out, size = 2L, endian = "little")
writeBin(charToRaw(header), out)
for (node in c(roots, branches)) writeBin(node, out)
close(out)
