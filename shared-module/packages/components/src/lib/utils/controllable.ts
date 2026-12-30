import React, { useEffect } from "react"

type SetValueAction<T> = T | ((currentValue: T) => T)

interface UseControllableStateOptions<T> {
  value?: T | undefined
  defaultValue: T
  onChange?: ((value: T) => void) | undefined
}

export function useControllableState<T>({
  value,
  defaultValue,
  onChange,
}: UseControllableStateOptions<T>) {
  const [uncontrolledValue, setUncontrolledValue] = React.useState(defaultValue)
  const isControlled = value !== undefined
  const resolvedValue = isControlled ? value : uncontrolledValue
  const resolvedValueRef = React.useRef(resolvedValue)
  const isControlledRef = React.useRef(isControlled)
  const onChangeRef = React.useRef(onChange)

  useEffect(() => {
    resolvedValueRef.current = resolvedValue
  }, [resolvedValue])

  useEffect(() => {
    isControlledRef.current = isControlled
  }, [isControlled])

  useEffect(() => {
    onChangeRef.current = onChange
  }, [onChange])

  const setValue = React.useCallback((nextValue: SetValueAction<T>) => {
    const currentValue = resolvedValueRef.current
    const valueToSet =
      typeof nextValue === "function"
        ? (nextValue as (currentValue: T) => T)(currentValue)
        : nextValue

    if (!isControlledRef.current) {
      setUncontrolledValue(valueToSet)
    }

    if (!Object.is(currentValue, valueToSet)) {
      onChangeRef.current?.(valueToSet)
    }
  }, [])

  return [resolvedValue, setValue] as const
}
