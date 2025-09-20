#!/bin/bash

# Bass Trainer run script

if [ "$1" = "test" ]; then
    echo "Running in test signal mode..."
    cargo run --release --features test-signals
else
    echo "Running in normal mode..."
    cargo run --release
fi