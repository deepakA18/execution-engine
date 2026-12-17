# Strategy Engine — Engineering Design Document

Status: Draft
Author: Deepak Agashe
Language: Rust
Created: 15 December 2026

## 1. Overview

What is a strategy engine?
- 
engine with logic for making market decision based on market data
What role does it play in a quantitative trading system?
In quantitative trading system, it helps to optimize the trade executions based on different stratgies which runs on different market data of different assets like liquid or thin-liquid assets

## 2. Problem Statement

What problems does this project solve?
- Finding fast and optimal trade execution strategies for market orders 
Why is a dedicated strategy engine necessary?
- 
What challenges arise when implementing multiple strategies?
- 

## 3. Goals

- Support pluggable trading strategies.
- Process historical and real-time market data.
- Maintain strategy-specific state.
- Generate trading signals and target positions.
- Support deterministic historical replay.
- Enable performance measurement.

## 4. Non-Goals (MVP)

- Live order execution.
- Exchange connectivity for real-money trading.
- Building a matching engine.
- Distributed deployment.
- High-frequency trading optimizations.

## 5. System Architecture

### 5.1 High-Level Architecture

### 5.2 Component Responsibilities

### 5.3 Data Flow

### 5.4 Event-Driven vs Batch Processing

## 6. Core Components

### 6.1 Market Data

### 6.2 Event Dispatcher

### 6.3 Strategy Interface

### 6.4 Signal Generation

### 6.5 Strategy State Management

### 6.6 Target Position Calculation

### 6.7 Historical Replay

## 7. Data Models

### 7.1 MarketEvent

### 7.2 Instrument

### 7.3 Signal

### 7.4 Position

### 7.5 StrategyState

## 8. Strategy Implementations

### 8.1 Moving Average Crossover

### 8.2 Momentum Strategy

### 8.3 Mean Reversion Strategy

## 9. Engineering Design Decisions

### 9.1 Synchronous vs Asynchronous Processing

### 9.2 Static vs Dynamic Dispatch

### 9.3 Ownership and State Management

### 9.4 Channel-Based Communication

### 9.5 Numerical Precision

### 9.6 Event Ordering

## 10. Correctness and Invariants

## 11. Error Handling and Recovery

## 12. Performance Considerations

### 12.1 Event Processing Latency

### 12.2 Throughput

### 12.3 Memory Usage

## 13. Testing Strategy

- Unit tests
- Integration tests
- Property-based tests
- Deterministic replay tests
- Benchmarks

## 14. Limitations and Trade-offs

## 15. Implementation Roadmap

## 16. Open Questions

## 17. References

![architecture](image.png)